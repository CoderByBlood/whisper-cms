//! The `ContentFiles` port over the file system: lists a content folder without following links,
//! and reads files with a size limit.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use application::extensions::Entries;
use application::repository::Beginning;

use crate::files::read_error;

/// Content files on the local file system. Reads only; never writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContentDirectory;

impl ContentFiles for ContentDirectory {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        all(root)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        let metadata = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
        if metadata.file_type().is_symlink() {
            return Err(ReadError::IsLink);
        }
        let bytes = first_bytes(path, limit.saturating_add(1))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
            return Err(ReadError::TooLarge { limit });
        }
        Ok(bytes)
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        let metadata = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
        if metadata.file_type().is_symlink() {
            return Err(ReadError::IsLink);
        }
        if !metadata.is_file() {
            let reason = "it is not a file".to_owned();
            return Err(ReadError::Unreadable { reason });
        }
        let whole = metadata.len();
        let bytes = first_bytes(path, u64::try_from(most).unwrap_or(u64::MAX));
        bytes.map(|bytes| Beginning { bytes, whole })
    }
}

/// The first bytes of the file at `path`, at most `most`.
fn first_bytes(path: &Path, most: u64) -> Result<Vec<u8>, ReadError> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(most).read_to_end(&mut bytes))
        .map(|_| bytes)
        .map_err(|e| read_error(&e))
}

/// The most folders that are listed at a time.
const AT_ONCE: usize = 4;

/// All that is below `root`, in order of path, without following links. A site can have tens of thousands of files in
/// hundreds of folders, and most of the time to list them is spent waiting for the system, so several are at a time.
fn all(root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
    let first = top(root, usize::MAX)?;
    let folders = { first.iter() }.filter(|(_, kind)| matches!(kind, Kind::Folder));
    let folders: Vec<_> = folders.map(|(name, _)| name.clone()).collect();
    let next = AtomicUsize::new(0);
    let (sender, results) = mpsc::channel();
    thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(folders.len()) {
            let sender = sender.clone();
            scope.spawn(|| {
                let sender = sender;
                while let Some(folder) = folders.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // The receiver is there until all have ended.
                    let inside = walk_from(root, vec![(folder.clone(), Kind::Folder)], usize::MAX);
                    let _ = sender.send((folder, inside.found));
                }
            });
        }
    });
    drop(sender);
    let mut listed: HashMap<_, _> = results.into_iter().collect();
    let found = first.into_iter().flat_map(|(name, kind)| match kind {
        Kind::Folder => listed.remove(&name).unwrap_or_default(),
        Kind::Entry(kind) => vec![ContentEntry {
            path: PathBuf::from(name),
            kind,
        }],
    });
    Ok(found.collect())
}

/// What `root` itself has, which is no link.
fn top(root: &Path, most: usize) -> Result<Vec<(OsString, Kind)>, ReadError> {
    let metadata = fs::symlink_metadata(root).map_err(|e| read_error(&e))?;
    if metadata.file_type().is_symlink() {
        return Err(ReadError::IsLink);
    }
    listing(root, most).map_err(|e| read_error(&e))
}

/// What is below `root`, in order of path, without following links. Stops after `most` entries or
/// folders, `root` not counted, so that its memory is bounded.
pub(crate) fn walk(root: &Path, most: usize) -> Result<Entries, ReadError> {
    top(root, most).map(|first| walk_from(root, first, most))
}

/// As [`walk`], of only `first` of what `root` has.
fn walk_from(root: &Path, first: Vec<(OsString, Kind)>, most: usize) -> Entries {
    // How many entries, and how many folders, were listed.
    let folders_in = |listed: &[(OsString, Kind)]| {
        let kinds = listed.iter().map(|(_, kind)| kind);
        kinds.filter(|kind| matches!(kind, Kind::Folder)).count()
    };
    let mut folders = folders_in(&first);
    let mut entries = first.len() - folders;
    // The folders that this is in, each with what is left of it. What a folder has is in order, so all is.
    let mut way = vec![(PathBuf::new(), first.into_iter())];
    let mut found = Vec::new();
    while let Some((folder, left)) = way.last_mut() {
        if entries.max(folders) > most {
            break;
        }
        let Some((name, kind)) = left.next() else {
            way.pop();
            continue;
        };
        let path = folder.join(name);
        let kind = match kind {
            Kind::Entry(kind) => kind,
            Kind::Folder => match listing(&root.join(&path), most) {
                Ok(inside) => {
                    let more = folders_in(&inside);
                    folders += more;
                    entries += inside.len() - more;
                    way.push((path, inside.into_iter()));
                    continue;
                }
                Err(error) => {
                    entries += 1;
                    EntryKind::Unreadable(error.to_string())
                }
            },
        };
        found.push(ContentEntry { path, kind });
    }
    let complete = entries.max(folders) <= most;
    found.truncate(most);
    Entries { found, complete }
}

/// What a directory entry is.
enum Kind {
    Folder,
    Entry(EntryKind),
}

/// The names and kinds of the entries of `folder` in order, without following links: all, or so many
/// that more than `most` of them are folders or more than `most` are not. Fails when `folder` is not a folder or cannot be read.
fn listing(folder: &Path, most: usize) -> io::Result<Vec<(OsString, Kind)>> {
    let listed: io::Result<Vec<_>> = fs::read_dir(folder)?
        .take(most.saturating_mul(2).saturating_add(1))
        .map(|entry| {
            entry.map(|entry| {
                let kind = match entry.file_type() {
                    Ok(t) if t.is_symlink() => Kind::Entry(EntryKind::Link),
                    Ok(t) if t.is_dir() => Kind::Folder,
                    #[cfg(not(windows))]
                    Ok(t) if t.is_file() => Kind::Entry(EntryKind::File),
                    #[cfg(not(windows))]
                    _ => Kind::Entry(EntryKind::Other),
                    // Windows reports every entry that is not a link as a file or a folder, and
                    // keeps the kind from the listing, so nothing else can be found there.
                    #[cfg(windows)]
                    _ => Kind::Entry(EntryKind::File),
                };
                (entry.file_name(), kind)
            })
        })
        .collect();
    listed.map(|mut listed| {
        listed.sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
        listed
    })
}
