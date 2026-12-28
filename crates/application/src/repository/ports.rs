//! The ports of the site repository.

use std::path::Path;

use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::policy::SigningKey;
use domain::repository::{
    BlobId, CheckedOut, CommitId, FileChange, IntegrityReport, LineCommit, ObjectId,
    RepositoryPath, TreeEntry, UncommittedChange, VerifiedRecord, WorkingCopyUpdate,
};
use domain::secrets::SecretValue;

use super::{GitError, TreeReadError};

/// How closely [`SiteRepository::verify`] looks at the files of the working copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkingFiles {
    /// It reads each of them.
    Read,
    /// As an update does: it reads those that may have changed since an update last read them, by their size and times.
    AsRecorded,
}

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
    /// the remote's default branch, creates the local branch of the same name at the commit
    /// `start`, which must be in its history, and writes that commit's files into the working
    /// copy. Environment branches are fetched by the first pull. On any
    /// failure, everything it created is removed (FR-003).
    ///
    /// # Errors
    ///
    /// [`GitError::DestinationNotEmpty`], [`GitError::Unreachable`],
    /// [`GitError::CredentialsRefused`], [`GitError::Credentials`],
    /// [`GitError::TrustedCommitMissing`] when the default branch does not contain `start`, and
    /// [`GitError::Io`].
    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        start: &CommitId,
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

/// A commit as its signature is verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    /// The commit.
    pub id: CommitId,
    /// Its parents, the first parent first.
    pub parents: Vec<CommitId>,
    /// Its signature, exactly as the commit holds it, if it is signed.
    pub signature: Option<Vec<u8>>,
    /// The bytes the signature is over: the commit without its signature.
    pub payload: Vec<u8>,
}

/// A file path a commit changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangedPath {
    /// A path that can be part of a site.
    Valid(RepositoryPath),
    /// A path that cannot, as text as far as it is text.
    Refused(String),
}

/// The first bytes of a file, and how many it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    /// The first bytes: as many as were asked for, or all of a shorter file.
    pub bytes: Vec<u8>,
    /// The size of the whole file in bytes.
    pub whole: u64,
}

impl Beginning {
    /// The beginning of the file with `bytes`, of at most `most` bytes.
    ///
    /// ```
    /// use application::repository::Beginning;
    ///
    /// let beginning = Beginning::of(b"soup".to_vec(), 2);
    /// assert_eq!((beginning.bytes, beginning.whole), (b"so".to_vec(), 4));
    /// ```
    #[must_use]
    pub fn of(mut bytes: Vec<u8>, most: usize) -> Self {
        let whole = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        bytes.truncate(most);
        Self { bytes, whole }
    }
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
    /// `credentials` for a token only if the remote requires one. This ends within about ten minutes whatever
    /// the remote sends, and sooner when it falls silent.
    ///
    /// # Errors
    ///
    /// [`GitError::Unreachable`], [`GitError::TooSlow`], [`GitError::CredentialsRefused`],
    /// [`GitError::Credentials`], and [`GitError::Io`].
    fn fetch(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError>;

    /// The remote's commit for each of `branches` at `source`, or `None` when the remote has no such branch, as
    /// [`SiteRepository::fetch`] returns them. Gets none of them, and changes nothing here.
    ///
    /// # Errors
    ///
    /// [`GitError::Unreachable`], [`GitError::CredentialsRefused`], and [`GitError::Credentials`].
    fn remote_heads(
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

    /// Whether the repository has the commit `commit`.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when its objects cannot be read.
    fn holds(&self, commit: &CommitId) -> Result<bool, GitError>;

    /// The commits from `tip` back through each first parent, ending with `until`, or with the
    /// first commit that has no parent when `until` is not among them.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the history cannot be read.
    fn first_parents(&self, tip: &CommitId, until: &CommitId) -> Result<Vec<CommitId>, GitError>;

    /// Every commit that is `tip` or in its history, but is neither one of `hidden` nor in the
    /// history of one, in any order.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the history cannot be read.
    fn commits(&self, hidden: &[CommitId], tip: &CommitId) -> Result<Vec<CommitRecord>, GitError>;

    /// The path of every file `commit` adds, removes, or changes compared with its first parent,
    /// or of every file it has when it has no parent. A change of a file's kind counts. In any
    /// order.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when a tree cannot be read.
    fn changed_paths(&self, commit: &CommitId) -> Result<Vec<ChangedPath>, GitError>;

    /// The newest verified commit of each branch, as last recorded; empty when none was.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the record cannot be understood, and [`GitError::Io`].
    fn verified(&self) -> Result<VerifiedRecord, GitError>;

    /// Records `record` in place of the last one, completely or not at all. The record is kept
    /// with the repository and never committed.
    ///
    /// # Errors
    ///
    /// [`GitError::Io`].
    fn record_verified(&self, record: &VerifiedRecord) -> Result<(), GitError>;

    /// Whether [`SiteRepositories::clone_from`] made this repository and [`Self::finish`] was not called since. Its
    /// branches are not where the remote's are then, however often the program was ended meanwhile.
    fn unfinished(&self) -> bool;

    /// Notes that the branches of the remote were brought here.
    ///
    /// # Errors
    ///
    /// [`GitError::Io`].
    fn finish(&self) -> Result<(), GitError>;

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

    /// The uncommitted changes of the working copy under `under`, which names files or folders
    /// by repository path: tracked files whose bytes differ from the Git index, tracked files that
    /// are absent, and files that are not tracked, sorted by path (specs/010-content-index
    /// research R5). Names starting with `.` are ignored, as the content check ignores them.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the Git index cannot be read, and [`GitError::Io`].
    fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>, GitError>;

    /// The commit an unfinished working-copy update was writing, if one was interrupted; the
    /// next [`SiteRepository::update_working_copy`] finishes it. Reads only the record of the
    /// update, so it is cheap to ask before every rebuild (specs/010-content-index research R4).
    ///
    /// # Errors
    ///
    /// [`GitError::NoRepository`] when the clone is gone.
    fn unfinished_update(&self) -> Result<Option<CommitId>, GitError>;

    /// Checks the branches of `environments`, every object in their histories, and the working
    /// copy, without writing anything (FR-008, FR-009). A branch whose commit is neither in the
    /// history of `trusted` nor in that of the branch's recorded verified commit is a problem. An
    /// implementation that has no record of the `files` reads each of them.
    ///
    /// # Errors
    ///
    /// [`GitError::Io`] when the repository cannot be read at all.
    fn verify(
        &self,
        environments: &Environments,
        trusted: Option<&CommitId>,
        files: WorkingFiles,
    ) -> Result<IntegrityReport, GitError>;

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

    /// The first bytes of the file at `path` in `commit`'s tree, at most `most`, and its size. They are the
    /// same however the repository keeps the file, and only one that Git keeps as its difference from another
    /// is unpacked whole. Links, directories, and submodules are refused.
    ///
    /// # Errors
    ///
    /// [`TreeReadError::NotFound`], [`TreeReadError::NotAFile`], and [`TreeReadError::Git`].
    fn beginning(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        most: usize,
    ) -> Result<Beginning, TreeReadError>;

    /// The commits of `tip`'s own line, oldest first: the commit its first parents lead back to,
    /// and so on to `tip`. A merged branch is not part of it (specs/015-redirects research R3).
    /// If `known` is one of them, only it and those after it, and no earlier commit is read
    /// (specs/039-live-content-updates research R4).
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when a commit of it is missing, as in a shallow clone, or cannot be
    /// read.
    fn line(&self, tip: &CommitId, known: Option<&CommitId>) -> Result<Vec<LineCommit>, GitError>;

    /// The files under `under`, which names files or folders, whose bytes differ between `before`
    /// and `commit`, sorted by path; every file under `under` when `before` is `None`. Links and
    /// submodules count as absent, and so do files whose path cannot be part of a site. A change
    /// of mode alone is none.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when a tree cannot be read.
    fn changed_files(
        &self,
        commit: &CommitId,
        before: Option<&CommitId>,
        under: &[RepositoryPath],
    ) -> Result<Vec<FileChange>, GitError>;

    /// What identifies the file or folder at each of `paths` in `commit`, with everything in it; `None` for one that
    /// is not there. Two that are equal have the same id, in whichever commit.
    ///
    /// # Errors
    ///
    /// [`GitError::Damaged`] when the commit or a tree cannot be read.
    fn objects(
        &self,
        commit: &CommitId,
        paths: &[RepositoryPath],
    ) -> Result<Vec<Option<ObjectId>>, GitError>;

    /// The bytes of a file that [`SiteRepository::changed_files`] named. One larger than `limit`
    /// is refused before it is read.
    ///
    /// # Errors
    ///
    /// [`TreeReadError::TooLarge`] and [`TreeReadError::Git`].
    fn read_blob(&self, blob: &BlobId, limit: u64) -> Result<Vec<u8>, TreeReadError>;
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

/// Why a signature does not say who signed a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SignatureError {
    /// Not an SSH signature, or one by a key type that is not accepted.
    #[error("not an SSH signature by a supported key type")]
    Unsupported,
    /// An SSH signature that is malformed, was made for something else, or does not match the
    /// content.
    #[error("not valid for the content")]
    Bad,
}

/// What a signature was made for. It is part of what is signed, so one made for one purpose never
/// counts for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignedContent {
    /// A commit, signed by Git.
    Commit,
    /// The list of an extension package's files (specs/020-extension-packages research R3).
    ExtensionPackage,
}

/// Verifies signatures on commits and extension packages.
pub trait SignatureVerifier {
    /// The key that made `signature` over `payload`, to sign `content`. It says nothing about
    /// whose key it is. Reads no clock, file, or configuration. The signature of a package must be,
    /// byte for byte, as `ssh-keygen` writes it, so that no byte of a package can be changed; white
    /// space around that of a commit does not matter.
    ///
    /// # Errors
    ///
    /// A [`SignatureError`].
    fn verify(
        &self,
        content: SignedContent,
        signature: &[u8],
        payload: &[u8],
    ) -> Result<SigningKey, SignatureError>;
}
