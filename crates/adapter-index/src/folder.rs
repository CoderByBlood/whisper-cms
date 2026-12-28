//! The folder of the index as `tantivy` sees it. On Windows, a file cannot be replaced while a process
//! has it open, and cannot be opened while it is replaced: both are over in a moment, so they are tried
//! again.
//!
//! `tantivy` keeps a list of the files that it made, to know which it may remove. It writes that list
//! again, and waits until the disk has it, for each file of a segment: half of what a small rebuild waits
//! for. Here the list is not kept but read from the folder, where it cannot differ from what is there.
//!
//! It also waits for the disk after each file of a segment. But no file counts before `meta.json` names it,
//! and before that is replaced `tantivy` calls `sync_directory`: that waits for all of them here, side by
//! side.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::{self, sleep};
use std::time::Duration;

use tantivy::directory::error::{
    DeleteError, LockError, OpenDirectoryError, OpenReadError, OpenWriteError,
};
use tantivy::directory::{
    AntiCallToken, DirectoryLock, FileHandle, Lock, MmapDirectory, TerminatingWrite, WatchCallback,
    WatchHandle, WritePtr,
};
use tantivy::{Directory, TantivyError};

/// How often something is tried that Windows denies. Elsewhere, what is denied stays so.
const TRIES: u32 = if cfg!(windows) { 1_000 } else { 1 };

/// The pause between two tries.
const PAUSE: Duration = Duration::from_millis(2);

/// The list of the files that `tantivy` made.
const MADE: &str = ".managed.json";

/// Whether `name` is that of a file of a segment: the number of the segment in 32 digits, and what the
/// file holds.
fn of_segment(name: &str) -> bool {
    name.split_once('.').is_some_and(|(segment, holds)| {
        let plain = |character: char| character.is_ascii_alphanumeric() || character == '.';
        segment.len() == 32
            && segment.bytes().all(|digit| digit.is_ascii_hexdigit())
            && holds.chars().all(plain)
    })
}

/// The folder of an index, whose files may be read and replaced by several processes at once.
#[derive(Clone, Debug)]
pub struct IndexFolder {
    path: PathBuf,
    files: MmapDirectory,
    written: Arc<Written>,
}

/// How many files are waited for side by side.
const AT_ONCE: usize = 8;

/// How many written files may be waited for later: each stays open until then.
const LATER: usize = 48;

/// The files that were written, but may not be on the disk yet; or, for good, why one could not be put
/// there, as the disk need not say so twice.
#[derive(Debug)]
struct Written(Mutex<Result<Vec<Arc<File>>, Arc<io::Error>>>);

impl Written {
    /// Has `file` waited for later, and waits now if those are many.
    fn add(&self, file: &Arc<File>) -> io::Result<()> {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let many = files.as_mut().is_ok_and(|files| {
            files.push(Arc::clone(file));
            files.len() >= LATER
        });
        drop(files);
        if many { self.wait() } else { Ok(()) }
    }

    /// Waits until the disk has every file. Who calls this meanwhile waits too.
    fn wait(&self) -> io::Result<()> {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = files
            .clone()
            .and_then(|files| on_disk(&files).map_err(Arc::new));
        *files = waited.clone().map(|()| Vec::new());
        waited.map_err(io::Error::other)
    }
}

/// Waits until the disk has `files`.
fn on_disk(files: &[Arc<File>]) -> io::Result<()> {
    let each = files.len().div_ceil(AT_ONCE).max(1);
    let (done, waited) = mpsc::channel();
    thread::scope(|scope| {
        for files in files.chunks(each) {
            let done = done.clone();
            scope.spawn(move || done.send(files.iter().try_for_each(|file| file.sync_data())));
        }
        drop(done);
    });
    waited.iter().collect()
}

/// A file of a segment while it is written.
struct Writing {
    file: Arc<File>,
    written: Arc<Written>,
}

impl Write for Writing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.as_ref().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_ref().flush()
    }
}

impl TerminatingWrite for Writing {
    fn terminate_ref(&mut self, _: AntiCallToken) -> io::Result<()> {
        self.written.add(&self.file)
    }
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
            written: Arc::new(Written(Mutex::new(Ok(Vec::new())))),
        })
    }

    /// The names of the files of segments that are in the folder, as `tantivy` writes such a list.
    fn made(&self) -> io::Result<Vec<u8>> {
        fs::read_dir(&self.path).map(|files| {
            let names: BTreeSet<String> = files
                .flatten()
                .filter_map(|file| file.file_name().into_string().ok())
                .filter(|name| of_segment(name))
                .collect();
            // No character of such a name means anything in JSON.
            let names: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
            format!("[{}]", names.join(",")).into_bytes()
        })
    }
}

/// The bytes of the file at `path`, which another process may be replacing.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    patiently(|| fs::read(path))
}

/// What `attempt` gives, tried again while it is denied.
pub fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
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
        let mut new = OpenOptions::new();
        new.write(true).create_new(true);
        let file = new.open(self.path.join(path));
        file.map(|file| {
            let written = Arc::clone(&self.written);
            let file = Arc::new(file);
            BufWriter::new(Box::new(Writing { file, written }) as _)
        })
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => OpenWriteError::FileAlreadyExists(path.to_path_buf()),
            _ => OpenWriteError::wrap_io_error(error, path.to_path_buf()),
        })
    }

    fn atomic_read(&self, path: &Path) -> Result<Vec<u8>, OpenReadError> {
        let bytes = if path == Path::new(MADE) {
            self.made()
        } else {
            read(&self.path.join(path))
        };
        bytes.map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => OpenReadError::FileDoesNotExist(path.to_path_buf()),
            _ => OpenReadError::wrap_io_error(error, path.to_path_buf()),
        })
    }

    fn atomic_write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        if path == Path::new(MADE) {
            return Ok(());
        }
        patiently(|| self.files.atomic_write(path, data))
    }

    fn sync_directory(&self) -> io::Result<()> {
        self.written
            .wait()
            .and_then(|()| self.files.sync_directory())
    }

    fn acquire_lock(&self, lock: &Lock) -> Result<DirectoryLock, LockError> {
        self.files.acquire_lock(lock)
    }

    fn watch(&self, callback: WatchCallback) -> Result<WatchHandle, TantivyError> {
        self.files.watch(callback)
    }
}
