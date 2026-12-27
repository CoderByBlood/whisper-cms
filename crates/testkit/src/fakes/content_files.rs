//! The in-memory fake of the `ContentFiles` port.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use application::repository::Beginning;

/// What the fake holds at a path.
#[derive(Clone, Debug)]
enum Entry {
    Folder,
    File(Vec<u8>),
    Link,
    Unreadable(String),
    /// A file that is there and cannot be read, for this reason.
    Closed(String),
    Other,
}

/// Files and folders in memory. Nothing it lists or reads changes it, and every read is recorded,
/// so tests can see what was read.
#[derive(Debug, Default)]
pub struct FakeContentFiles {
    entries: BTreeMap<PathBuf, Entry>,
    // Interior mutability: the port reads through `&self`, and tests inspect what was read
    // afterwards. A `Mutex` keeps the fake `Sync`.
    reads: Mutex<Vec<PathBuf>>,
}

impl FakeContentFiles {
    /// Adds `entry` at `path`, and folders for its ancestors.
    fn with(mut self, path: &Path, entry: Entry) -> Self {
        let ancestors = path.ancestors().skip(1);
        for ancestor in ancestors.filter(|a| !a.as_os_str().is_empty()) {
            self.entries
                .entry(ancestor.to_path_buf())
                .or_insert(Entry::Folder);
        }
        self.entries.insert(path.to_path_buf(), entry);
        self
    }

    /// A fake in which `path` is a folder.
    #[must_use]
    pub fn with_folder(self, path: &Path) -> Self {
        self.with(path, Entry::Folder)
    }

    /// A fake in which `path` is a file holding `bytes`.
    #[must_use]
    pub fn with_file(self, path: &Path, bytes: impl Into<Vec<u8>>) -> Self {
        self.with(path, Entry::File(bytes.into()))
    }

    /// A fake in which `path` is a link.
    #[must_use]
    pub fn with_link(self, path: &Path) -> Self {
        self.with(path, Entry::Link)
    }

    /// A fake in which `path` is a folder that cannot be read, for `reason`.
    #[must_use]
    pub fn with_unreadable(self, path: &Path, reason: &str) -> Self {
        self.with(path, Entry::Unreadable(reason.to_owned()))
    }

    /// A fake in which `path` is a file that cannot be read, for `reason`.
    #[must_use]
    pub fn with_closed(self, path: &Path, reason: &str) -> Self {
        self.with(path, Entry::Closed(reason.to_owned()))
    }

    /// A fake in which `path` is neither a file, a folder, nor a link.
    #[must_use]
    pub fn with_other(self, path: &Path) -> Self {
        self.with(path, Entry::Other)
    }

    /// How many folders there are below `root`, at any depth.
    pub(super) fn folders(&self, root: &Path) -> usize {
        self.entries
            .iter()
            .filter(|(path, entry)| {
                matches!(entry, Entry::Folder) && path.starts_with(root) && path.as_path() != root
            })
            .count()
    }

    /// Every path read so far, in order.
    #[must_use]
    pub fn reads(&self) -> Vec<PathBuf> {
        self.reads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ContentFiles for FakeContentFiles {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        match self.entries.get(root) {
            None => return Err(ReadError::NotFound),
            Some(Entry::Link) => return Err(ReadError::IsLink),
            Some(Entry::Folder) => {}
            Some(_) => {
                return Err(ReadError::Unreadable {
                    reason: "it is not a folder".to_owned(),
                });
            }
        }
        let mut closed: Vec<&Path> = Vec::new();
        let mut listed = Vec::new();
        for (path, entry) in self.entries.range(root.to_path_buf()..) {
            let Ok(relative) = path.strip_prefix(root) else {
                break;
            };
            if relative.as_os_str().is_empty() || closed.iter().any(|c| path.starts_with(c)) {
                continue;
            }
            let kind = match entry {
                Entry::Folder => continue,
                Entry::File(_) | Entry::Closed(_) => EntryKind::File,
                Entry::Link => EntryKind::Link,
                Entry::Unreadable(reason) => EntryKind::Unreadable(reason.clone()),
                Entry::Other => EntryKind::Other,
            };
            if kind != EntryKind::File {
                closed.push(path);
            }
            listed.push(ContentEntry {
                path: relative.to_path_buf(),
                kind,
            });
        }
        Ok(listed)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.reads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(path.to_path_buf());
        match self.entries.get(path) {
            None => Err(ReadError::NotFound),
            Some(Entry::Link) => Err(ReadError::IsLink),
            Some(Entry::File(bytes)) if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit => {
                Err(ReadError::TooLarge { limit })
            }
            Some(Entry::File(bytes)) => Ok(bytes.clone()),
            Some(Entry::Closed(reason)) => Err(ReadError::Unreadable {
                reason: reason.clone(),
            }),
            Some(_) => Err(ReadError::Unreadable {
                reason: "it is not a file".to_owned(),
            }),
        }
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        let bytes = self.read(path, u64::MAX)?;
        Ok(Beginning::of(bytes, most))
    }
}
