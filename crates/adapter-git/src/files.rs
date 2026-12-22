//! Delivering the files of one commit that visitors may ask for: media (specs/018-server-runtime
//! research R7), and a theme's assets.
//!
//! Git keeps a file compressed, and often as its difference from another, so it can only be read
//! whole. The first visitor to ask for a file has it written out once, named after its blob; from
//! then on it is read from there, a piece at a time.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use application::repository::TreeReadError;
use application::serving::{MediaError, MediaFile, SiteFiles};
use domain::media::{ServedPath, same_name};
use domain::repository::CommitId;
use gix::bstr::ByteSlice as _;
use gix::objs::tree::EntryKind;

use crate::changes::blob_id;
use crate::{damaged, open_options, tree};

/// The media files and assets of one commit.
#[derive(Debug)]
pub struct CommitFiles {
    repository: gix::ThreadSafeRepository,
    commit: CommitId,
    cache: PathBuf,
    /// Interior mutability: files are asked for on many threads, and each is written by one, one
    /// file at a time, so that memory holds no more than the largest.
    writing: Mutex<()>,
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
            .and_then(|()| {
                gix::ThreadSafeRepository::open_opts(repository, open_options())
                    .map_err(|error| unreadable(&damaged(error)))
            })
            .map(|repository| Self {
                repository,
                commit: commit.clone(),
                cache: cache.to_path_buf(),
                writing: Mutex::new(()),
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
