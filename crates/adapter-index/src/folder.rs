//! The folder of the index as `tantivy` sees it. On Windows, a file cannot be replaced while a process
//! has it open, and cannot be opened while it is replaced: both are over in a moment, so they are tried
//! again.

use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

use tantivy::directory::error::{
    DeleteError, LockError, OpenDirectoryError, OpenReadError, OpenWriteError,
};
use tantivy::directory::{
    DirectoryLock, FileHandle, Lock, MmapDirectory, WatchCallback, WatchHandle, WritePtr,
};
use tantivy::{Directory, TantivyError};

/// How often something is tried that Windows denies. Elsewhere, what is denied stays so.
const TRIES: u32 = if cfg!(windows) { 1_000 } else { 1 };

/// The pause between two tries.
const PAUSE: Duration = Duration::from_millis(2);

/// The folder of an index, whose files may be read and replaced by several processes at once.
#[derive(Clone, Debug)]
pub struct IndexFolder {
    path: PathBuf,
    files: MmapDirectory,
}

impl IndexFolder {
    /// The folder at `path`.
    ///
    /// # Errors
    ///
    /// There is no folder at `path`, or it cannot be read.
    pub fn open(path: &Path) -> Result<Self, OpenDirectoryError> {
        MmapDirectory::open(path).map(|files| Self {
            path: path.to_path_buf(),
            files,
        })
    }
}

/// The bytes of the file at `path`, which another process may be replacing.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    patiently(|| fs::read(path))
}

/// What `attempt` gives, tried again while it is denied.
fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let first = Err(io::ErrorKind::PermissionDenied.into());
    let tried = (0..TRIES).try_fold(first, |_, tries| {
        sleep(PAUSE * tries.min(1));
        match attempt() {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                ControlFlow::Continue(Err(error))
            }
            done => ControlFlow::Break(done),
        }
    });
    match tried {
        ControlFlow::Continue(result) | ControlFlow::Break(result) => result,
    }
}

impl Directory for IndexFolder {
    // `dyn`: the trait of `tantivy` fixes this signature.
    fn get_file_handle(&self, path: &Path) -> Result<Arc<dyn FileHandle>, OpenReadError> {
        self.files.get_file_handle(path)
    }

    fn delete(&self, path: &Path) -> Result<(), DeleteError> {
        self.files.delete(path)
    }

    fn exists(&self, path: &Path) -> Result<bool, OpenReadError> {
        self.files.exists(path)
    }

    fn open_write(&self, path: &Path) -> Result<WritePtr, OpenWriteError> {
        self.files.open_write(path)
    }

    fn atomic_read(&self, path: &Path) -> Result<Vec<u8>, OpenReadError> {
        read(&self.path.join(path)).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => OpenReadError::FileDoesNotExist(path.to_path_buf()),
            _ => OpenReadError::wrap_io_error(error, path.to_path_buf()),
        })
    }

    fn atomic_write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        patiently(|| self.files.atomic_write(path, data))
    }

    fn sync_directory(&self) -> io::Result<()> {
        self.files.sync_directory()
    }

    fn acquire_lock(&self, lock: &Lock) -> Result<DirectoryLock, LockError> {
        self.files.acquire_lock(lock)
    }

    fn watch(&self, callback: WatchCallback) -> Result<WatchHandle, TantivyError> {
        self.files.watch(callback)
    }
}
