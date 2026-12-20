//! The in-memory fake of the `PackageFiles` port.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::ReadError;
use application::content::ContentFiles as _;
use application::extensions::{Entries, PackageFiles};

use super::FakeContentFiles;

/// Packages in memory. Nothing it lists or reads changes it, unless a test asked for that, and every
/// read is recorded with its limit.
#[derive(Debug, Default)]
pub struct FakePackageFiles {
    files: FakeContentFiles,
    later: BTreeMap<PathBuf, Vec<u8>>,
    // Interior mutability: the port reads through `&self`, and tests inspect what was read
    // afterwards. A `Mutex` keeps the fake `Sync`.
    reads: Mutex<Vec<(PathBuf, u64)>>,
}

impl FakePackageFiles {
    /// A fake in which `path` is a file holding `bytes`.
    #[must_use]
    pub fn with_file(mut self, path: &Path, bytes: impl Into<Vec<u8>>) -> Self {
        self.files = self.files.with_file(path, bytes);
        self
    }

    /// A fake in which `path` is a folder.
    #[must_use]
    pub fn with_folder(mut self, path: &Path) -> Self {
        self.files = self.files.with_folder(path);
        self
    }

    /// A fake in which `path` is a link.
    #[must_use]
    pub fn with_link(mut self, path: &Path) -> Self {
        self.files = self.files.with_link(path);
        self
    }

    /// A fake in which `path` is a folder that cannot be read, for `reason`.
    #[must_use]
    pub fn with_unreadable(mut self, path: &Path, reason: &str) -> Self {
        self.files = self.files.with_unreadable(path, reason);
        self
    }

    /// A fake in which `path` is neither a file, a folder, nor a link.
    #[must_use]
    pub fn with_other(mut self, path: &Path) -> Self {
        self.files = self.files.with_other(path);
        self
    }

    /// A fake in which the file at `path` is changed to `bytes` after it was read once.
    #[must_use]
    pub fn changing(mut self, path: &Path, bytes: impl Into<Vec<u8>>) -> Self {
        self.later.insert(path.to_path_buf(), bytes.into());
        self
    }

    /// Every path read so far with the limit, in order.
    #[must_use]
    pub fn reads(&self) -> Vec<(PathBuf, u64)> {
        self.reads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl PackageFiles for FakePackageFiles {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        self.files.entries(root).map(|mut found| {
            let complete = found.len().max(self.files.folders(root)) <= most;
            found.truncate(most);
            Entries { found, complete }
        })
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        let mut reads = self.reads.lock().unwrap_or_else(PoisonError::into_inner);
        let again = reads.iter().any(|(read, _)| read == path);
        reads.push((path.to_path_buf(), limit));
        drop(reads);
        match self.later.get(path).filter(|_| again) {
            Some(bytes) => Ok(bytes.clone()),
            None => self.files.read(path, limit),
        }
    }
}
