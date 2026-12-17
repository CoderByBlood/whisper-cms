//! The ports of the site repository.

use std::path::Path;

use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::repository::{
    CheckedOut, CommitId, IntegrityReport, RepositoryPath, TreeEntry, WorkingCopyUpdate,
};
use domain::secrets::SecretValue;

use super::{GitError, TreeReadError};

/// Opens and clones site repositories. Implementations never read the user's or the system's
/// Git configuration and never run a program the repository configures (FR-016).
pub trait SiteRepositories {
    /// A repository this opens or clones.
    type Repository: SiteRepository;

    /// The repository at `path`, or `None` when there is none. Never contacts a remote and never
    /// writes.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] for a repository that cannot be opened, and [`GitError::Io`].
    fn open(&self, path: &Path) -> Result<Option<Self::Repository>, GitError>;

    /// Clones `source` into `path`, which must not exist or must be an empty directory: fetches
    /// the remote's default branch, creates the local branch of the same name, and writes its
    /// files into the working copy. Environment branches are fetched by the first pull. On any
    /// failure, everything it created is removed (FR-003).
    ///
    /// # Errors
    ///
    /// [`GitError::DestinationNotEmpty`], [`GitError::Unreachable`],
    /// [`GitError::CredentialsRefused`], [`GitError::Credentials`], and [`GitError::Io`].
    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        credentials: &impl RemoteCredentials,
    ) -> Result<Self::Repository, GitError>;
}

/// One branch to move in [`SiteRepository::move_branches`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchMove {
    /// The branch.
    pub branch: BranchName,
    /// Where it must be now: `None` when it must not exist yet.
    pub from: Option<CommitId>,
    /// Where it moves to.
    pub to: CommitId,
}

/// One site repository.
pub trait SiteRepository {
    /// The commit `branch` points to, if the branch exists.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the branch cannot be read.
    fn head(&self, branch: &BranchName) -> Result<Option<CommitId>, GitError>;

    /// The branch the working copy holds and its commit; `None` when it holds no commit yet.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when `HEAD` cannot be read.
    fn checked_out(&self) -> Result<Option<CheckedOut>, GitError>;

    /// Fetches `branches` from `source` into remote-tracking references only, and returns the
    /// remote's commit for each, or `None` when the remote has no such branch. Asks
    /// `credentials` for a token only if the remote requires one.
    ///
    /// # Errors
    ///
    /// [`GitError::Unreachable`], [`GitError::CredentialsRefused`], [`GitError::Credentials`],
    /// and [`GitError::Io`].
    fn fetch(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError>;

    /// Whether `ancestor` is `descendant` or in its history.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the history cannot be read.
    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError>;

    /// Moves every branch in `moves` in one transaction: all of them or none (FR-007). A branch
    /// that is no longer at its `from` commit fails the whole transaction.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the transaction cannot be committed, and [`GitError::Io`].
    fn move_branches(&self, moves: &[BranchMove]) -> Result<(), GitError>;

    /// Makes the working copy match the checked-out branch's commit, writing files exactly as
    /// committed, with no filter, attribute, or hook (research R6). Finishes an interrupted
    /// update; otherwise refuses when tracked files were changed outside Git.
    ///
    /// # Errors
    ///
    /// [`GitError::WorkingCopyChanged`] naming the changed files, [`GitError::Damaged`], and
    /// [`GitError::Io`].
    fn update_working_copy(&self) -> Result<WorkingCopyUpdate, GitError>;

    /// Checks the branches of `environments`, every object in their histories, and the working
    /// copy, without writing anything (FR-008, FR-009).
    ///
    /// # Errors
    ///
    /// [`GitError::Io`] when the repository cannot be read at all.
    fn verify(&self, environments: &Environments) -> Result<IntegrityReport, GitError>;

    /// The entries of the directory at `path` in `commit`'s tree, sorted by name.
    ///
    /// # Errors
    ///
    /// [`TreeReadError::NotFound`], [`TreeReadError::NotADirectory`], and
    /// [`TreeReadError::Git`].
    fn list(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
    ) -> Result<Vec<TreeEntry>, TreeReadError>;

    /// The bytes of the file at `path` in `commit`'s tree. Links, directories, and submodules are
    /// refused, and so is a file larger than `limit`, before it is read (FR-014).
    ///
    /// # Errors
    ///
    /// [`TreeReadError::NotFound`], [`TreeReadError::NotAFile`], [`TreeReadError::TooLarge`],
    /// and [`TreeReadError::Git`].
    fn read(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        limit: u64,
    ) -> Result<Vec<u8>, TreeReadError>;
}

/// Supplies the token for a remote, only when the remote asks for one (research R4).
pub trait RemoteCredentials {
    /// The token, or `None` when none is stored.
    ///
    /// # Errors
    ///
    /// [`GitError::Credentials`] when the secrets store cannot be read, and
    /// [`GitError::EnvironmentRequired`] when no environment was chosen for it.
    fn token(&self) -> Result<Option<SecretValue>, GitError>;
}
