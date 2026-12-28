//! The folder of the index: opening it, and starting to replace it (specs/030-site-search research
//! R15).

use std::fs::{self, File};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use application::index::{IndexError, IndexStore};
use domain::content::ContentTypes;
use tantivy::{Index, IndexReader, IndexSettings, ReloadPolicy, TantivyError};

use crate::folder::{IndexFolder, read};
use crate::layout::{Layout, damaged};
use crate::lists::Lists;
use crate::reader::SiteReader;
use crate::rebuild::{SiteRebuild, tidy, unwritable};

/// The file that names the committed segments. `tantivy` replaces it whole.
const COMMITTED: &str = "meta.json";

/// The file whose lock a rebuild holds. The system gives it back when the process ends.
const LOCK: &str = "rebuild.lock";

/// The file that all who use an index that is one of several have locked together. The system gives that back when a
/// process ends.
pub const IN_USE: &str = "in_use";

/// The content index of one site, in a folder. Any number of processes may read it, also while it is
/// rebuilt, and one at a time may rebuild it. Every file is checked each time it is opened.
#[derive(Clone, Debug)]
pub struct SiteIndex {
    folder: PathBuf,
    each: Option<NonZeroUsize>,
    /// What keeps the folder from being removed, if it is one of several.
    held: Option<Arc<File>>,
}

impl SiteIndex {
    /// The index in `folder`. Does no I/O.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            each: None,
            held: None,
        }
    }

    /// The index in `folder`, which stays for as long as somebody has `held`.
    pub(crate) const fn held(folder: PathBuf, held: Arc<File>) -> Self {
        Self {
            folder,
            each: None,
            held: Some(held),
        }
    }

    /// An index in the folder `name` of this one's, which holds that too.
    pub(crate) fn within(&self, name: &str) -> Self {
        Self {
            folder: self.folder.join(name),
            each: None,
            held: self.held.clone(),
        }
    }

    /// Copies the files of this index, but no lock and no folder in it, into that of `other`, which has none yet and is made if it is
    /// not there. What does not get to the disk is found when `other` is opened.
    pub(crate) fn copy_to(&self, other: &Self) -> Result<(), IndexError> {
        self.locked().and_then(|_lock| {
            let made = private_folder(&other.folder);
            let copied = made
                .and_then(|()| fs::read_dir(&self.folder))
                .and_then(|files| {
                    files.flatten().try_for_each(|file| {
                        let (from, to) = (file.path(), other.folder.join(file.file_name()));
                        // Windows turns away whoever wants the lock of a file while that is copied.
                        let is_lock = from
                            .extension()
                            .is_some_and(|extension| extension == "lock");
                        if is_lock || !from.is_file() || to.exists() {
                            return Ok(());
                        }
                        fs::copy(from, to).map(drop)
                    })
                });
            copied.map_err(unwritable(&other.folder))
        })
    }

    /// The index in `folder`, whose rebuilds leave a segment for every `each` records, as one that is
    /// stopped right after its commit does. It answers the same, only slower. For tests.
    #[must_use]
    pub const fn in_segments(folder: PathBuf, each: NonZeroUsize) -> Self {
        Self {
            folder,
            each: Some(each),
            held: None,
        }
    }

    /// What says which state is committed: `None` when there is no index.
    pub(crate) fn committed(&self) -> Result<Option<Vec<u8>>, IndexError> {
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

    /// The folder that it is in.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The content of the committed state.
    fn content(&self) -> Result<SiteReader, IndexError> {
        self.lists().and_then(SiteReader::new)
    }

    /// The records of the committed state, once every file of it is as it was written.
    pub(crate) fn lists(&self) -> Result<Lists, IndexError> {
        self.opened()
            .and_then(|index| {
                index.validate_checksum().and_then(|wrong| {
                    if wrong.is_empty() {
                        reader(&index).and_then(|reader| Lists::new(&reader.searcher()))
                    } else {
                        let wrong: Vec<_> =
                            wrong.iter().map(|file| file.to_string_lossy()).collect();
                        let reason = format!("wrong checksum of {}", wrong.join(", "));
                        Err(TantivyError::InternalError(reason))
                    }
                })
            })
            .map_err(damaged)
    }

    /// What `read` gives of a committed state, with what names that state.
    pub(crate) fn settled<T>(
        &self,
        read: impl Fn(&Self) -> Result<T, IndexError>,
    ) -> Result<(Vec<u8>, T), IndexError> {
        // Another process may commit, merge, or remove old files at any time. What was read counts only
        // if the committed state was the same before and after: a rebuild changes it a few times, so this
        // ends.
        std::iter::repeat_with(|| {
            let before = self.committed();
            let found = match &before {
                Ok(Some(state)) => read(self).map(|found| (state.clone(), found)),
                Ok(None) => Err(IndexError::Missing),
                Err(error) => Err(error.clone()),
            };
            (self.committed() == before).then_some(found)
        })
        .find_map(std::convert::identity)
        .unwrap_or(Err(IndexError::Missing))
    }

    /// The index to write into, in a folder that is made if it is not there, and the lock that whoever writes
    /// holds.
    pub(crate) fn to_write(&self) -> Result<(Index, File), IndexError> {
        private_folder(&self.folder)
            .map_err(unwritable(&self.folder))
            .and_then(|()| self.locked())
            .and_then(|lock| self.writable().map(|index| (index, lock)))
    }

    /// The lock that one who writes holds, in a folder that is there.
    fn locked(&self) -> Result<File, IndexError> {
        let mut options = File::options();
        options.create(true).truncate(false).write(true);
        options
            .open(self.folder.join(LOCK))
            .and_then(|lock| lock.try_lock().map_err(io::Error::from).map(|()| lock))
            .map_err(|error| match error.kind() {
                io::ErrorKind::WouldBlock => IndexError::InUse,
                _ => unwritable(&self.folder)(error),
            })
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

    /// Removes the index that is there, first the file that names its segments: without it, `tantivy`
    /// finds no index. Files that are left, as those that a process holds open on Windows, are not part
    /// of the next one.
    fn cleared(&self) -> io::Result<()> {
        fs::remove_file(self.folder.join(COMMITTED))
            .or_else(|error| if absent(&error) { Ok(()) } else { Err(error) })
            .and_then(|()| fs::read_dir(&self.folder))
            .map(|files| {
                files
                    .flatten()
                    .filter(|file| file.file_name() != LOCK && file.file_name() != IN_USE)
                    .for_each(|file| drop(fs::remove_file(file.path())));
            })
    }
}

/// Whether `error` says that a file is not there.
pub fn absent(error: &io::Error) -> bool {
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
pub fn private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(folder)
        .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o700)))
}

/// Makes `folder` and its parents, with the access rights of the site directory.
#[cfg(not(unix))]
pub fn private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

impl IndexStore for SiteIndex {
    type Index = SiteReader;
    type Rebuild = SiteRebuild;
    type Update = SiteRebuild;

    fn open(&self) -> Result<SiteReader, IndexError> {
        self.settled(Self::content).map(|(_, reader)| reader)
    }

    fn rebuild(&self, types: &ContentTypes) -> Result<SiteRebuild, IndexError> {
        self.to_write().and_then(|(index, lock)| {
            let folder = self.folder.clone();
            SiteRebuild::new((&index, lock), folder, types.clone(), self.each, false)
        })
    }

    fn update(&self, types: &ContentTypes) -> Result<SiteRebuild, IndexError> {
        let committed = { self.committed() }.and_then(|state| state.ok_or(IndexError::Missing));
        // Under the lock, what is found to be right stays so.
        let locked = committed.and_then(|_| self.locked());
        let whole = locked.and_then(|lock| self.content().map(|_| lock));
        whole.and_then(|lock| {
            let index = self.opened().map_err(unwritable(&self.folder));
            index.and_then(|index| {
                let folder = self.folder.clone();
                SiteRebuild::new((&index, lock), folder, types.clone(), self.each, true)
            })
        })
    }

    fn tidy(&self) -> Result<(), IndexError> {
        self.committed().and_then(|state| {
            state.map_or(Ok(()), |_| {
                self.locked().and_then(|_lock| {
                    let tidied = self.opened().and_then(|index| tidy(&index));
                    tidied.map_err(unwritable(&self.folder))
                })
            })
        })
    }
}
