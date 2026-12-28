//! Delivering the files of one commit that visitors may ask for: media (specs/018-server-runtime
//! research R7), and a theme's assets.
//!
//! Git keeps a file compressed, and often as its difference from another, so it can only be read
//! whole. The first visitor to ask for a file has it written out once, named after its blob; from
//! then on it is read from there, a piece at a time.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use application::repository::TreeReadError;
use application::serving::{MediaError, MediaFile, SiteFiles};
use domain::extension::EXTENSIONS_DIRECTORY;
use domain::media::{MEDIA_DIRECTORY, ServedPath, same_name};
use domain::repository::{CommitId, RepositoryPath};
use gix::bstr::ByteSlice as _;
use gix::objs::tree::EntryKind;

use crate::changes::{blob_id, changed_files};
use crate::{damaged, open_options, tree};

/// The media files and assets of one commit.
#[derive(Debug)]
pub struct CommitFiles {
    repository: gix::ThreadSafeRepository,
    path: PathBuf,
    commit: CommitId,
    cache: PathBuf,
    /// Interior mutability: files are asked for on many threads, and each is written by one, one
    /// file at a time, so that memory holds no more than the largest. The files of other commits have the same.
    writing: Arc<Mutex<()>>,
}

impl CommitFiles {
    /// The files of `commit` in the `repository`, delivered from the folder `cache`, which is
    /// emptied first: nothing in it is needed, and what an earlier server left may be incomplete.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`] when the repository cannot be opened, and
    /// [`MediaError::Unwritable`].
    pub fn open(repository: &Path, commit: &CommitId, cache: &Path) -> Result<Self, MediaError> {
        let emptied = if cache.exists() {
            fs::remove_dir_all(cache)
        } else {
            Ok(())
        };
        emptied
            .and_then(|()| fs::create_dir_all(cache))
            .map_err(unwritable(cache))
            .and_then(|()| Self::of(repository, commit, (cache, Arc::default())))
    }

    /// The files of `commit` in the repository at `path`, as it is now: one that is open does not find all of what
    /// comes later.
    fn of(
        path: &Path,
        commit: &CommitId,
        (cache, writing): (&Path, Arc<Mutex<()>>),
    ) -> Result<Self, MediaError> {
        gix::ThreadSafeRepository::open_opts(path, open_options())
            .map_err(|error| unreadable(&damaged(error)))
            .map(|repository| Self {
                repository,
                path: path.to_path_buf(),
                commit: commit.clone(),
                cache: cache.to_path_buf(),
                writing,
            })
    }

    /// The files of another `commit` of the same repository, delivered from the same folder: what was written there
    /// stays in use, as each file is named after what it holds.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`] when the repository cannot be opened.
    pub fn at(&self, commit: &CommitId) -> Result<Self, MediaError> {
        Self::of(&self.path, commit, (&self.cache, Arc::clone(&self.writing)))
    }

    /// Removes from the folder what the commit does not have, but for what somebody still reads where the system
    /// does not remove that. Whoever asks for it at an earlier commit has it written again.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`] when the commit cannot be read, and [`MediaError::Unwritable`] when the folder
    /// cannot.
    pub fn tidy(&self) -> Result<(), MediaError> {
        let folders = [MEDIA_DIRECTORY, EXTENSIONS_DIRECTORY].map(RepositoryPath::new);
        let folders: Vec<RepositoryPath> = folders.into_iter().filter_map(Result::ok).collect();
        let all = changed_files(
            &self.repository.to_thread_local(),
            &self.commit,
            None,
            &folders,
        );
        all.map_err(|error| unreadable(&error)).and_then(|all| {
            let kept = all.into_iter().filter_map(|file| file.is);
            let kept: BTreeSet<String> = kept.map(|blob| blob.to_string()).collect();
            let _nobody_writes = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
            let there = fs::read_dir(&self.cache).map_err(unwritable(&self.cache))?;
            { there.flatten() }
                .filter(|file| !kept.contains(&*file.file_name().to_string_lossy()))
                .for_each(|file| drop(fs::remove_file(file.path())));
            Ok(())
        })
    }

    /// The written file of `wanted`, if it is there in full.
    fn written(&self, wanted: &MediaFile) -> Option<File> {
        File::open(self.cache.join(wanted.blob.to_string()))
            .ok()
            .filter(|file| {
                file.metadata()
                    .is_ok_and(|found| found.len() == wanted.size)
            })
    }

    /// Writes the file of `wanted`, under another name until it is complete, and gives its path.
    fn write(&self, wanted: &MediaFile) -> Result<PathBuf, MediaError> {
        let path = self.cache.join(wanted.blob.to_string());
        let unfinished = path.with_extension("new");
        tree::read_blob(&self.repository.to_thread_local(), &wanted.blob, u64::MAX)
            .map_err(|error| unreadable(&error))
            .and_then(|bytes| {
                fs::create_dir_all(&self.cache)
                    .and_then(|()| fs::write(&unfinished, bytes))
                    .and_then(|()| fs::rename(&unfinished, &path))
                    .map_err(unwritable(&path))
            })
            .map(|()| path)
    }
}

impl SiteFiles for CommitFiles {
    type File = File;

    fn find(&self, path: &ServedPath) -> Result<Option<MediaFile>, MediaError> {
        let repository = self.repository.to_thread_local();
        match locate(&repository, &self.commit, path) {
            Ok((id, EntryKind::Blob | EntryKind::BlobExecutable)) => repository
                .find_header(id)
                .map(|header| {
                    Some(MediaFile {
                        blob: blob_id(id),
                        size: header.size(),
                    })
                })
                .map_err(|error| unreadable(&damaged(error))),
            Ok(_) | Err(TreeReadError::NotFound) => Ok(None),
            Err(error) => Err(unreadable(&error)),
        }
    }

    fn open(&self, wanted: &MediaFile) -> Result<File, MediaError> {
        if let Some(file) = self.written(wanted) {
            return Ok(file);
        }
        let _one_at_a_time = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        // Another thread may have written it while this one waited.
        self.written(wanted).map_or_else(
            || {
                self.write(wanted)
                    .and_then(|path| File::open(&path).map_err(unwritable(&path)))
            },
            Ok,
        )
    }
}

/// The object of `path` and its kind: of the file with that very name, or else of one whose name only
/// writes its accents another way.
fn locate(
    repository: &gix::Repository,
    commit: &CommitId,
    path: &ServedPath,
) -> Result<(gix::ObjectId, EntryKind), TreeReadError> {
    tree::locate(repository, commit, path.path(), tree::exactly).or_else(|error| {
        if error == TreeReadError::NotFound && !path.path().as_str().is_ascii() {
            tree::locate(repository, commit, path.path(), |name, asked| {
                name.to_str().is_ok_and(|name| same_name(name, asked))
            })
        } else {
            Err(error)
        }
    })
}

/// A repository that cannot be read.
fn unreadable(error: &impl ToString) -> MediaError {
    MediaError::Damaged {
        reason: error.to_string(),
    }
}

/// An I/O failure at `path`, for `map_err`.
fn unwritable(path: &Path) -> impl FnOnce(io::Error) -> MediaError {
    let path = path.to_path_buf();
    move |error| MediaError::Unwritable {
        path,
        reason: error.to_string(),
    }
}
