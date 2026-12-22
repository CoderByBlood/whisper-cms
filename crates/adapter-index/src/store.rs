//! The index file and the one database handle each [`RedbIndex`] keeps (research R2, R3).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::index::{IndexError, IndexStore};
use redb::{Builder, Database, DatabaseError, TransactionError};

use crate::reader::RedbReader;
use crate::rebuild::RedbRebuild;
use crate::tables::damaged;

/// The name of the index file in its folder.
pub const INDEX_FILE: &str = "content.redb";

/// The most memory the database keeps pages in. Its own default, 1 GiB, lets a server of 10,000 posts
/// grow to 200 MB without answering faster (specs/018-server-runtime research R12, specs/025-theme-runtime research R20).
const MEMORY: usize = 4 * 1024 * 1024;

/// What opens and creates databases.
fn databases() -> Builder {
    let mut builder = Database::builder();
    builder.set_cache_size(MEMORY);
    builder
}

/// The content index of one site, in `<folder>/content.redb`. The database is opened on first
/// use and kept open, shared by every reader and the rebuild, and by readers still alive when
/// the index is dropped; while it is open, no other process can open it (`redb`'s
/// `ExclusiveWriter` mode).
#[derive(Debug)]
pub struct RedbIndex {
    folder: PathBuf,
    database: Mutex<Option<Arc<Database>>>,
}

impl RedbIndex {
    /// The index in `folder`. Does no I/O.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            database: Mutex::new(None),
        }
    }

    /// The index file.
    #[must_use]
    pub fn file(&self) -> PathBuf {
        self.folder.join(INDEX_FILE)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<Database>>> {
        self.database.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Creates the folder and the file, or opens the file; a file that cannot be opened, being
    /// damaged or of another format, is replaced by an empty one.
    fn create(&self) -> Result<Database, IndexError> {
        fs::create_dir_all(&self.folder).map_err(unwritable(&self.folder))?;
        let file = self.file();
        match databases().create(&file) {
            Ok(database) => Ok(database),
            Err(DatabaseError::DatabaseAlreadyOpen) => Err(IndexError::InUse),
            Err(_) => fs::remove_file(&file)
                .map_err(unwritable(&file))
                .and_then(|()| databases().create(&file).map_err(unwritable(&file))),
        }
    }
}

/// An index that cannot be created or written at `path`.
fn unwritable<E: ToString>(path: &Path) -> impl FnOnce(E) -> IndexError {
    let path = path.to_path_buf();
    move |error| IndexError::Unwritable {
        path,
        reason: error.to_string(),
    }
}

/// What a failure to open an existing file means.
fn open_error(error: DatabaseError) -> IndexError {
    match error {
        DatabaseError::DatabaseAlreadyOpen => IndexError::InUse,
        other => damaged(other),
    }
}

/// What a failure to start the rebuild's transaction means: another rebuild of this database is
/// running, or the store fails.
#[expect(
    clippy::obfuscated_if_else,
    reason = "branch-free, so the storage failures no test can cause leave no uncovered region"
)]
fn begin_error(error: TransactionError) -> IndexError {
    let in_use = matches!(error, TransactionError::WouldBlock);
    in_use
        .then_some(IndexError::InUse)
        .unwrap_or(damaged(error))
}

impl IndexStore for RedbIndex {
    type Index = RedbReader;
    type Rebuild = RedbRebuild;

    fn open(&self) -> Result<RedbReader, IndexError> {
        let mut held = self.lock();
        let database = match held.take() {
            Some(database) => database,
            None if self.file().is_file() => {
                Arc::new(databases().open(self.file()).map_err(open_error)?)
            }
            None => return Err(IndexError::Missing),
        };
        let read = redb::ReadableDatabase::begin_read(database.as_ref());
        *held = Some(Arc::clone(&database));
        read.map_err(damaged)
            .and_then(|read| RedbReader::new(database, read))
    }

    fn rebuild(&self) -> Result<RedbRebuild, IndexError> {
        let mut held = self.lock();
        let database = match held.take() {
            Some(database) => database,
            None => Arc::new(self.create()?),
        };
        let write = database.try_begin_write();
        *held = Some(database);
        RedbRebuild::new(write.map_err(begin_error)?)
    }
}
