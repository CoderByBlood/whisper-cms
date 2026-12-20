//! The `ContentFiles` port over the file system: lists a content folder without following links,
//! and reads files with a size limit.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use application::extensions::Entries;

use crate::files::read_error;

/// Content files on the local file system. Reads only; never writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContentDirectory;

impl ContentFiles for ContentDirectory {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        walk(root, usize::MAX).map(|entries| entries.found)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        let metadata = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
        if metadata.file_type().is_symlink() {
            return Err(ReadError::IsLink);
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes))
            .map_err(|e| read_error(&e))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
            return Err(ReadError::TooLarge { limit });
        }
        Ok(bytes)
    }
}

/// What is below `root`, in order of path, without following links. Stops after `most` entries or
/// folders, `root` not counted, so that its memory is bounded.
pub(crate) fn walk(root: &Path, most: usize) -> Result<Entries, ReadError> {
    let metadata = fs::symlink_metadata(root).map_err(|e| read_error(&e))?;
    if metadata.file_type().is_symlink() {
        return Err(ReadError::IsLink);
    }
    let mut waiting = Vec::new();
    let mut folders = 0;
    let mut found = Vec::new();
    let mut folder = PathBuf::new();
    let mut listed = listing(root, most).map_err(|e| read_error(&e))?;
    loop {
        for (name, kind) in listed {
            let path = folder.join(name);
            match kind {
                Kind::Folder => {
                    folders += 1;
                    waiting.push(path);
                }
                Kind::Entry(kind) => found.push(ContentEntry { path, kind }),
            }
        }
        if found.len().max(folders) > most {
            break;
        }
        let Some(next) = waiting.pop() else {
            break;
        };
        listed = listing(&root.join(&next), most).unwrap_or_else(|e| {
            found.push(ContentEntry {
                path: next.clone(),
                kind: EntryKind::Unreadable(e.to_string()),
            });
            Vec::new()
        });
        folder = next;
    }
    let complete = found.len().max(folders) <= most;
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.truncate(most);
    Ok(Entries { found, complete })
}

/// What a directory entry is.
enum Kind {
    Folder,
    Entry(EntryKind),
}

/// The names and kinds of the entries of `folder`, without following links: all, or so many
/// that more than `most` of them are folders or more than `most` are not. Fails when `folder` is not a folder or cannot be read.
fn listing(folder: &Path, most: usize) -> io::Result<Vec<(std::ffi::OsString, Kind)>> {
    fs::read_dir(folder)?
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
        .collect()
}
