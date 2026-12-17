//! The `ContentFiles` port over the file system: lists a content folder without following links,
//! and reads files with a size limit.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};

use crate::files::read_error;

/// Content files on the local file system. Reads only; never writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContentDirectory;

impl ContentFiles for ContentDirectory {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        let metadata = fs::symlink_metadata(root).map_err(|e| read_error(&e))?;
        if metadata.file_type().is_symlink() {
            return Err(ReadError::IsLink);
        }
        let mut folders = vec![(PathBuf::new(), listing(root).map_err(|e| read_error(&e))?)];
        let mut entries = Vec::new();
        while let Some((folder, listed)) = folders.pop() {
            for (name, kind) in listed {
                let path = folder.join(name);
                match kind {
                    Kind::Folder => match listing(&root.join(&path)) {
                        Ok(inner) => folders.push((path, inner)),
                        Err(e) => entries.push(ContentEntry {
                            path,
                            kind: EntryKind::Unreadable(e.to_string()),
                        }),
                    },
                    Kind::Entry(kind) => entries.push(ContentEntry { path, kind }),
                }
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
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

/// What a directory entry is.
enum Kind {
    Folder,
    Entry(EntryKind),
}

/// The names and kinds of the entries of `folder`, without following links. Fails when `folder`
/// is not a folder or cannot be read.
fn listing(folder: &Path) -> io::Result<Vec<(std::ffi::OsString, Kind)>> {
    fs::read_dir(folder)?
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
