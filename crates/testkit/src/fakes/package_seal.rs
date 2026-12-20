//! The fake of the `PackageSeal` port.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::configuration::{WriteError, WriteErrorKind};
use application::extensions::PackageSeal;
use domain::extension::{FileList, PackagePath};

/// Package folders in memory, of which it holds only what sealing writes and removes.
#[derive(Debug, Default)]
pub struct FakePackageSeal {
    failing: bool,
    // Interior mutability: the port writes through `&self`, and tests inspect the files afterwards.
    // A `Mutex` keeps the fake `Sync`.
    files: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
}

impl FakePackageSeal {
    /// A fake that writes nothing and fails.
    #[must_use]
    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }

    /// A fake in which there is a file `path` of `bytes`.
    #[must_use]
    pub fn with_file(self, path: &Path, bytes: &[u8]) -> Self {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_path_buf(), bytes.to_vec());
        self
    }

    /// The bytes of the file at `path`.
    #[must_use]
    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .cloned()
    }
}

impl PackageSeal for FakePackageSeal {
    fn seal(&self, folder: &Path, list: &FileList) -> Result<(), WriteError> {
        let path = folder.join(PackagePath::LIST);
        if self.failing {
            return Err(WriteError {
                path,
                kind: WriteErrorKind::Io {
                    reason: "the disk is full".to_owned(),
                },
            });
        }
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        files.remove(&folder.join(PackagePath::SIGNATURE));
        files.insert(path, list.text().into_bytes());
        Ok(())
    }
}
