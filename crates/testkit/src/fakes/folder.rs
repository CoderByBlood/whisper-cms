//! The fake of the `PackageFolder` port.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;

/// Package folders in memory: the files of each, by their paths in it.
#[derive(Debug, Default)]
pub struct MemoryFolder {
    failing: bool,
    // Interior mutability: the port writes through `&self`, and tests inspect the files afterwards.
    // A `Mutex` keeps the fake `Sync`.
    folders: Mutex<BTreeMap<PathBuf, BTreeMap<String, Vec<u8>>>>,
}

impl MemoryFolder {
    /// A fake that writes nothing and fails.
    #[must_use]
    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }

    /// Puts `bytes` at `path` in `folder`, as something other than the port would.
    pub fn put(&self, folder: &Path, path: &str, bytes: &[u8]) {
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(folder.to_path_buf())
            .or_default()
            .insert(path.to_owned(), bytes.to_vec());
    }

    /// The bytes at `path` in `folder`.
    #[must_use]
    pub fn file(&self, folder: &Path, path: &str) -> Option<Vec<u8>> {
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(folder)
            .and_then(|files| files.get(path).cloned())
    }

    /// The paths of the files in `folder`, in order.
    #[must_use]
    pub fn paths(&self, folder: &Path) -> Vec<String> {
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(folder)
            .map_or_else(Vec::new, |files| files.keys().cloned().collect())
    }
}

impl PackageFolder for MemoryFolder {
    fn replace(&self, folder: &Path, files: &[(PackagePath, Vec<u8>)]) -> Result<(), FolderError> {
        if self.failing {
            return Err(FolderError::Io {
                path: folder.to_path_buf(),
                reason: "the disk is full".to_owned(),
            });
        }
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let held = folders.entry(folder.to_path_buf()).or_default();
        let is_package = held.contains_key(PackagePath::MANIFEST);
        let presentation =
            |path: &str| path.starts_with("templates/") || path.starts_with("assets/");
        let ours = |path: &str| {
            let single = [
                PackagePath::MANIFEST,
                PackagePath::MODULE,
                PackagePath::LIST,
                PackagePath::SIGNATURE,
            ];
            single.contains(&path) || (is_package && presentation(path))
        };
        let others: Vec<String> = held.keys().filter(|path| !ours(path)).cloned().collect();
        if !others.is_empty() {
            return Err(FolderError::Occupied {
                folder: folder.to_path_buf(),
                files: others,
            });
        }
        held.retain(|path, _| !presentation(path));
        held.remove(PackagePath::MODULE);
        held.remove(PackagePath::LIST);
        held.remove(PackagePath::SIGNATURE);
        for (path, bytes) in files {
            held.insert(path.as_str().to_owned(), bytes.clone());
        }
        Ok(())
    }
}
