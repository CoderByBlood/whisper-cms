//! The folder of the index: opening it, and starting to replace it (specs/030-site-search research
//! R15).

use std::fs::{self, File};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use application::index::{IndexError, IndexStore};
use domain::content::ContentTypes;
use tantivy::{Index, IndexReader, IndexSettings, ReloadPolicy, Searcher, TantivyError};

use crate::folder::{IndexFolder, read};
use crate::layout::{Layout, damaged};
use crate::lists::Lists;
use crate::reader::SiteReader;
use crate::rebuild::{SiteRebuild, unwritable};

/// The file that names the committed segments. `tantivy` replaces it whole.
const COMMITTED: &str = "meta.json";

/// The file whose lock a rebuild holds. The system gives it back when the process ends.
const LOCK: &str = "rebuild.lock";

/// The file whose lock the writing of a sitemap holds besides, so that a rebuild can wait for its end.
const SITEMAP_LOCK: &str = "sitemap.lock";

/// The content index of one site, in a folder. Any number of processes may read it, also while it is
/// rebuilt, and one at a time may rebuild it. Every file is checked each time it is opened.
#[derive(Clone, Debug)]
pub struct SiteIndex {
    folder: PathBuf,
    each: Option<NonZeroUsize>,
    /// Whether a rebuild keeps the sitemap.
    keeps: bool,
    /// Whether a rebuild waits while a sitemap is written.
    waits: bool,
}

impl SiteIndex {
    /// The index in `folder`. Does no I/O.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            each: None,
            keeps: false,
            waits: false,
        }
    }

    /// The same index, whose rebuilds wait while another process writes a sitemap, which takes seconds,
    /// instead of failing. A thread that writes one itself would wait without end.
    #[must_use]
    pub fn waiting_for_sitemap(self) -> Self {
        Self {
            waits: true,
            ..self
        }
    }

    /// The same index, whose rebuilds keep the sitemap that is there, if it is whole. It says itself what
    /// it was made for, so a server that starts can go on with it after a commit that changes nothing of
    /// it (specs/038-sitemaps-discovery research R2).
    #[must_use]
    pub fn keeping_sitemap(self) -> Self {
        Self {
            keeps: true,
            ..self
        }
    }

    /// The index in `folder`, whose rebuilds leave a segment for every `each` records, as one that is
    /// stopped right after its commit does. It answers the same, only slower. For tests.
    #[must_use]
    pub const fn in_segments(folder: PathBuf, each: NonZeroUsize) -> Self {
        Self {
            folder,
            each: Some(each),
            keeps: false,
            waits: false,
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
        self.checked(Lists::new).and_then(SiteReader::new)
    }

    /// The sitemap of the committed state.
    pub(crate) fn sitemap(&self) -> Result<Lists, IndexError> {
        self.checked(Lists::of_sitemap)
    }

    /// The index as it is, to write a sitemap into, and what it has of the former one. The caller holds
    /// the lock.
    pub(crate) fn for_sitemap(&self) -> Result<(Index, Lists), IndexError> {
        self.opened().map_err(damaged).and_then(|index| {
            if index.schema() != Layout::new().0 {
                return Err(IndexError::Missing);
            }
            reader(&index)
                .and_then(|reader| Lists::of_sitemap(&reader.searcher()))
                .map_err(damaged)
                .map(|lists| (index, lists))
        })
    }

    /// What `lists` gives of the committed state, once every file of it is as it was written.
    fn checked(
        &self,
        lists: fn(&Searcher) -> Result<Lists, TantivyError>,
    ) -> Result<Lists, IndexError> {
        self.opened()
            .and_then(|index| {
                index.validate_checksum().and_then(|wrong| {
                    if wrong.is_empty() {
                        reader(&index).and_then(|reader| lists(&reader.searcher()))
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

    /// The lock that one who writes holds, in a folder that is there.
    fn locked(&self) -> Result<File, IndexError> {
        self.lock(LOCK, |lock| lock.try_lock().map_err(io::Error::from))
    }

    /// The locks of one who writes a sitemap.
    pub(crate) fn locked_for_sitemap(&self) -> Result<[File; 2], IndexError> {
        let own = self.lock(SITEMAP_LOCK, |lock| {
            lock.try_lock().map_err(io::Error::from)
        })?;
        Ok([self.locked()?, own])
    }

    /// The lock of a rebuild. The other one is only held until this one is there: no sitemap can be begun
    /// in between.
    fn locked_for_rebuild(&self) -> Result<File, IndexError> {
        let _own = if self.waits {
            Some(self.lock(SITEMAP_LOCK, File::lock)?)
        } else {
            None
        };
        self.locked()
    }

    /// The file `name`, locked as `take` does it.
    fn lock(&self, name: &str, take: fn(&File) -> io::Result<()>) -> Result<File, IndexError> {
        let mut options = File::options();
        options.create(true).truncate(false).write(true);
        options
            .open(self.folder.join(name))
            .and_then(|lock| take(&lock).map(|()| lock))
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
                    .filter(|file| file.file_name() != LOCK && file.file_name() != SITEMAP_LOCK)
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
        self.settled(Self::content).map(|(_, reader)| reader)
    }

    fn rebuild(&self, types: &ContentTypes) -> Result<SiteRebuild, IndexError> {
        private_folder(&self.folder)
            .map_err(unwritable(&self.folder))
            .and_then(|()| self.locked_for_rebuild())
            .and_then(|lock| {
                // Its files are read as they were checked, so that no damage is taken over.
                let kept = self.keeps.then(|| self.sitemap().ok()).flatten();
                self.writable()
                    .and_then(|index| {
                        let folder = self.folder.clone();
                        SiteRebuild::new(&index, lock, folder, types.clone(), self.each)
                    })
                    .and_then(|rebuild| match kept {
                        Some(sitemap) => rebuild.keep(&sitemap),
                        None => Ok(rebuild),
                    })
            })
    }
}
