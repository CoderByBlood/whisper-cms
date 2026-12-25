//! The folder of the index: opening it, and starting to replace it (specs/030-site-search research
//! R15).

use std::fs::{self, File};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use application::index::{IndexError, IndexStore};
use domain::content::ContentTypes;
use tantivy::{Index, IndexReader, IndexSettings, ReloadPolicy, TantivyError};

use crate::folder::{IndexFolder, read};
use crate::layout::{Layout, damaged};
use crate::lists::Lists;
use crate::reader::SiteReader;
use crate::rebuild::{SiteRebuild, unwritable};

/// The file that names the committed segments. `tantivy` replaces it whole.
const COMMITTED: &str = "meta.json";

/// The files that say what is in the folder. Without them, `tantivy` finds no index there.
const DESCRIBING: [&str; 2] = [COMMITTED, ".managed.json"];

/// The file whose lock a rebuild holds. The system gives it back when the process ends.
const LOCK: &str = "rebuild.lock";

/// The content index of one site, in a folder. Any number of processes may read it, also while it is
/// rebuilt, and one at a time may rebuild it. Every file is checked each time it is opened.
#[derive(Clone, Debug)]
pub struct SiteIndex {
    folder: PathBuf,
    each: Option<NonZeroUsize>,
}

impl SiteIndex {
    /// The index in `folder`. Does no I/O.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self { folder, each: None }
    }

    /// The index in `folder`, whose rebuilds leave a segment for every `each` records, as one that is
    /// stopped right after its commit does. It answers the same, only slower. For tests.
    #[must_use]
    pub const fn in_segments(folder: PathBuf, each: NonZeroUsize) -> Self {
        Self {
            folder,
            each: Some(each),
        }
    }

    /// What says which state is committed: `None` when there is no index.
    fn committed(&self) -> Result<Option<Vec<u8>>, IndexError> {
        match read(&self.folder.join(COMMITTED)) {
            Ok(state) => Ok(Some(state)),
            Err(error) if absent(&error) => Ok(None),
            Err(error) => Err(damaged(error)),
        }
    }

    /// The index that is in the folder.
    fn opened(&self) -> Result<Index, TantivyError> {
        IndexFolder::open(&self.folder)
            .map_err(TantivyError::from)
            .and_then(Index::open)
    }

    /// The committed state, once every file of it is as it was written.
    fn checked(&self) -> Result<SiteReader, IndexError> {
        self.opened()
            .and_then(|index| {
                index.validate_checksum().and_then(|wrong| {
                    if wrong.is_empty() {
                        reader(&index).and_then(|reader| Lists::new(reader.searcher()))
                    } else {
                        let wrong: Vec<_> =
                            wrong.iter().map(|file| file.to_string_lossy()).collect();
                        let reason = format!("wrong checksum of {}", wrong.join(", "));
                        Err(TantivyError::InternalError(reason))
                    }
                })
            })
            .map_err(damaged)
            .and_then(SiteReader::new)
    }

    /// The index to write into: the one there is, or a new one if there is none, it cannot be opened,
    /// or it has other fields. The caller holds the lock.
    fn writable(&self) -> Result<Index, IndexError> {
        let (schema, _) = Layout::new();
        let found = self.opened().ok();
        found
            .filter(|index| index.schema() == schema)
            .map_or_else(
                || {
                    self.cleared()
                        .map_err(TantivyError::from)
                        .and_then(|()| IndexFolder::open(&self.folder).map_err(TantivyError::from))
                        .and_then(|folder| Index::create(folder, schema, IndexSettings::default()))
                },
                Ok,
            )
            .map_err(unwritable(&self.folder))
    }

    /// Removes the index that is there. Files that are left, as those that a process holds open on
    /// Windows, are not part of the next one.
    fn cleared(&self) -> io::Result<()> {
        DESCRIBING
            .iter()
            .try_for_each(|name| match fs::remove_file(self.folder.join(name)) {
                Err(error) if !absent(&error) => Err(error),
                _ => Ok(()),
            })
            .and_then(|()| fs::read_dir(&self.folder))
            .map(|files| {
                files
                    .flatten()
                    .filter(|file| file.file_name() != LOCK)
                    .for_each(|file| drop(fs::remove_file(file.path())));
            })
    }
}

/// Whether `error` says that a file is not there.
fn absent(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

/// A reader of the committed state of `index`, which never moves to another by itself.
fn reader(index: &Index) -> Result<IndexReader, TantivyError> {
    index
        .reader_builder()
        .reload_policy(ReloadPolicy::Manual)
        // The records are read through readers of our own.
        .doc_store_cache_num_blocks(0)
        .try_into()
}

/// Makes `folder` and its parents; on Unix only its owner can open it (R-38).
#[cfg(unix)]
fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(folder)
        .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o700)))
}

/// Makes `folder` and its parents, with the access rights of the site directory.
#[cfg(not(unix))]
fn private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

impl IndexStore for SiteIndex {
    type Index = SiteReader;
    type Rebuild = SiteRebuild;

    fn open(&self) -> Result<SiteReader, IndexError> {
        // Another process may commit, merge, or remove old files at any time. What was opened counts
        // only if the committed state was the same before and after: a rebuild changes it a few times,
        // so this ends.
        std::iter::repeat_with(|| {
            let before = self.committed();
            let opened = match &before {
                Ok(Some(_)) => self.checked(),
                Ok(None) => Err(IndexError::Missing),
                Err(error) => Err(error.clone()),
            };
            (self.committed() == before).then_some(opened)
        })
        .find_map(std::convert::identity)
        .unwrap_or(Err(IndexError::Missing))
    }

    fn rebuild(&self, types: &ContentTypes) -> Result<SiteRebuild, IndexError> {
        private_folder(&self.folder)
            .and_then(|()| {
                let mut options = File::options();
                options.create(true).truncate(false).write(true);
                options.open(self.folder.join(LOCK))
            })
            .and_then(|lock| lock.try_lock().map(|()| lock).map_err(io::Error::from))
            .map_err(|error| match error.kind() {
                io::ErrorKind::WouldBlock => IndexError::InUse,
                _ => unwritable(&self.folder)(error),
            })
            .and_then(|lock| {
                self.writable().and_then(|index| {
                    let folder = self.folder.clone();
                    SiteRebuild::new(&index, lock, folder, types.clone(), self.each)
                })
            })
    }
}
