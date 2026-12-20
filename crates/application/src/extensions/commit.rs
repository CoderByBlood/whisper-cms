//! The packages in one commit, read from its Git tree.

use std::cell::OnceCell;
use std::path::Path;

use domain::repository::CommitId;

use super::{Entries, PackageFiles};
use crate::configuration::ReadError;
use crate::index::CommitContent;
use crate::repository::{GitError, SiteRepository, TreeReadError};

/// [`PackageFiles`] over the tree of one commit of a repository: paths are relative to the top of the
/// repository, so the folder of the packages is `extensions`. Links are never followed.
#[derive(Debug)]
pub struct CommitPackages<'a, R> {
    content: CommitContent<'a, R>,
    failure: OnceCell<GitError>,
}

impl<'a, R: SiteRepository> CommitPackages<'a, R> {
    /// The packages of `commit` in `repository`.
    #[must_use]
    pub const fn new(repository: &'a R, commit: CommitId) -> Self {
        Self {
            content: CommitContent::new(repository, commit),
            failure: OnceCell::new(),
        }
    }

    /// The first error of the repository itself that kept something from being read. What was found
    /// since says nothing of the packages.
    #[must_use]
    pub fn failure(self) -> Option<GitError> {
        self.failure.into_inner()
    }

    /// Remembers `error`, if it is one of the repository and the first.
    fn note(&self, error: &TreeReadError) {
        if let TreeReadError::Git(error) = error {
            let _ = self.failure.set(error.clone());
        }
    }
}

impl<R: SiteRepository> PackageFiles for CommitPackages<'_, R> {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        self.content
            .some_entries(root, most, |error| self.note(error))
            .map(|(found, complete)| Entries { found, complete })
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.content
            .read_noting(path, limit, |error| self.note(error))
    }
}
