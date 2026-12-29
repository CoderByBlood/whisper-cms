//! The Git adapter: creating, opening, cloning, pulling, verifying, and reading site repositories
//! with `gix`, isolated from any user or system Git configuration (specs/007-git-repository-access
//! research R1–R9), and reading what verifying commit signatures needs
//! (specs/008-commit-signer-verification research R2–R8). It never runs hooks, filters, or credential helpers, and never writes a token
//! into a repository.

mod beginning;
mod branches;
mod changes;
mod files;
mod history;
mod locked;
mod package;
mod references;
mod remote;
mod tree;
mod unpacked;
mod verify;
mod working_copy;

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use application::configuration::{InitializeError, RepositoryInitializer};
use application::repository::{
    Beginning, BranchMove, ChangedPath, CommitRecord, GitError, RemoteCredentials,
    SiteRepositories, SiteRepository, TreeReadError, WorkingFiles,
};
use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::repository::{
    BlobId, CheckedOut, CommitId, FileChange, IntegrityReport, LineCommit, ObjectId,
    RepositoryPath, TreeEntry, UncommittedChange, VerifiedRecord, WorkingCopyUpdate,
};

use beginning::Packs;
pub use files::CommitFiles;
use tree::LastDirectory;
use unpacked::Unpacked;

/// Creates, opens, and clones site repositories with `gix`.
#[derive(Clone, Debug, Default)]
pub struct GixRepositories {
    /// One more root certificate, in PEM, trusted for HTTPS remotes.
    trusted: Option<Arc<[u8]>>,
    /// Stops each working-copy update after its record and this many files, and each placing of a
    /// package after this many steps (crash tests).
    interrupt_after: Option<usize>,
    /// How long a remote may take.
    patience: Patience,
}

/// How long a remote may take (specs/039-live-content-updates research R10).
#[derive(Clone, Copy, Debug)]
struct Patience {
    /// To send anything at all.
    silent: Duration,
    /// To send all that a fetch asked for.
    whole: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            silent: Duration::from_secs(30),
            whole: Duration::from_mins(10),
        }
    }
}

impl GixRepositories {
    /// These repositories, giving up a remote that sends nothing for as long as `silent`, and a fetch that takes
    /// longer than `whole`. Without this, it is half a minute and ten minutes.
    #[must_use]
    pub fn with_patience(self, silent: Duration, whole: Duration) -> Self {
        Self {
            patience: Patience { silent, whole },
            ..self
        }
    }

    /// The repository at `path`.
    fn opened(&self, path: &Path) -> Result<GixRepository, GitError> {
        gix::open_opts(path, open_options())
            .map(|mut repository| {
                keep_unpacked(&mut repository);
                GixRepository {
                    repository,
                    path: path.to_path_buf(),
                    options: self.clone(),
                    last: RefCell::default(),
                    last_begun: RefCell::default(),
                    packs: RefCell::default(),
                }
            })
            .map_err(damaged)
    }

    /// These repositories, trusting the PEM certificate `pem` as a root for HTTPS remotes, in
    /// addition to those the platform trusts (research R3).
    ///
    /// # Errors
    ///
    /// [`GitError::InvalidCertificate`] when `pem` is not a PEM certificate.
    pub fn with_trusted_certificate(self, pem: &str) -> Result<Self, GitError> {
        // Building a client makes the TLS stack parse each certificate as a trust anchor.
        reqwest::Certificate::from_pem_bundle(pem.as_bytes())
            .map_err(text)
            .and_then(|certificates| {
                if certificates.is_empty() {
                    Err("no PEM certificate found".to_owned())
                } else {
                    reqwest::blocking::Client::builder()
                        .tls_certs_merge(certificates)
                        .build()
                        .map_err(text)
                }
            })
            .map(|_| Self {
                trusted: Some(Arc::from(pem.as_bytes())),
                ..self
            })
            .map_err(|reason| GitError::InvalidCertificate { reason })
    }

    /// These repositories, stopping each working-copy update after its record and `files`
    /// files with [`GitError::Io`], and each placing of a package after this many of its five steps,
    /// as a crash would. For crash tests only.
    #[must_use]
    pub fn interrupted(self, files: usize) -> Self {
        Self {
            interrupt_after: Some(files),
            ..self
        }
    }
}

/// Has `repository` keep the objects of packs that it read last.
fn keep_unpacked(repository: &mut gix::Repository) {
    let objects = &mut repository.objects;
    objects.set_pack_cache(|| Box::new(Unpacked::default()));
}

/// The options every repository is opened with: no system, user, or environment configuration,
/// no reflog, and a fixed identity for the reflog-free reference updates (research R8).
fn open_options() -> gix::open::Options {
    gix::open::Options::isolated().config_overrides([
        "core.logAllRefUpdates=false",
        "user.name=WhisperCMS",
        "user.email=whisper@localhost",
    ])
}

/// An I/O failure at `path`, for `map_err`.
fn io_error<E: ToString>(path: &Path) -> impl FnOnce(E) -> GitError {
    let path = path.to_path_buf();
    move |error| GitError::Io {
        path,
        reason: error.to_string(),
    }
}

/// An error's text, for `map_err`.
#[expect(clippy::needless_pass_by_value, reason = "passed to `map_err` by name")]
fn text(error: impl ToString) -> String {
    error.to_string()
}

/// A repository that `gix` cannot read, for `map_err`.
#[expect(clippy::needless_pass_by_value, reason = "passed to `map_err` by name")]
fn damaged(error: impl ToString) -> GitError {
    GitError::Damaged {
        reason: error.to_string(),
    }
}

impl RepositoryInitializer for GixRepositories {
    fn initialize(&self, path: &Path) -> Result<(), InitializeError> {
        create(path).map(drop).map_err(|e| InitializeError {
            path: path.to_path_buf(),
            reason: e.to_string(),
        })
    }
}

/// Creates an empty repository with a working copy at `path`, which must be missing or empty.
fn create(path: &Path) -> gix::Result<gix::Repository> {
    let options = gix::create::Options {
        destination_must_be_empty: Some(true),
        ..gix::create::Options::default()
    };
    gix::ThreadSafeRepository::init_opts(
        path,
        gix::create::Kind::WithWorktree,
        options,
        open_options(),
    )
    .map(Into::into)
}

/// A site repository opened with `gix`.
#[derive(Debug)]
pub struct GixRepository {
    repository: gix::Repository,
    path: PathBuf,
    options: GixRepositories,
    /// The directory of the file read last.
    last: RefCell<Option<LastDirectory>>,
    /// The directory of the file whose beginning was read last. An index reads those of pictures between whole
    /// posts, and neither may make it read the large directory of the other again.
    last_begun: RefCell<Option<LastDirectory>>,
    /// The packs that the beginnings of files were read from.
    packs: RefCell<Packs>,
}

impl SiteRepositories for GixRepositories {
    type Repository = GixRepository;

    fn open(&self, path: &Path) -> Result<Option<GixRepository>, GitError> {
        // A site repository always has a working copy, so its `.git` says it is there.
        if !path.join(".git").exists() {
            return Ok(None);
        }
        self.opened(path).map(Some)
    }

    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        start: &CommitId,
        credentials: &impl RemoteCredentials,
    ) -> Result<GixRepository, GitError> {
        let existed = path.exists();
        let empty = fs::read_dir(path).map_or(!existed, |mut entries| entries.next().is_none());
        if !empty {
            return Err(GitError::DestinationNotEmpty {
                path: path.to_path_buf(),
            });
        }
        // Cloned beside its place and then moved there whole, so that being interrupted, even by a
        // power failure, never leaves what looks like a repository (specs/018-server-runtime
        // research R4). What an interrupted clone left is removed first.
        let unfinished = unfinished(path);
        let _ = fs::remove_dir_all(&unfinished);
        let cloned = create(&unfinished)
            .map_err(io_error(&unfinished))
            .map(|repository| GixRepository {
                repository,
                path: unfinished.clone(),
                options: self.clone(),
                last: RefCell::default(),
                last_begun: RefCell::default(),
                packs: RefCell::default(),
            })
            // Closes the clone: Windows does not move a directory with open files.
            .and_then(|clone| {
                remote::clone_into(&clone, source, start, credentials)
                    .and_then(|()| history::begin(&clone))
            })
            .and_then(|()| put_in_place(&unfinished, path).map_err(io_error(path)))
            .and_then(|()| self.opened(path));
        if cloned.is_err() {
            let _ = fs::remove_dir_all(&unfinished);
            if existed {
                let _ = fs::create_dir_all(path);
            }
        }
        cloned
    }
}

/// Where the repository for `path` is cloned until it is whole: `repository.cloning` beside
/// `repository`.
fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.components().collect::<PathBuf>().into_os_string();
    name.push(".cloning");
    PathBuf::from(name)
}

/// Moves the directory `from` to `to`, which is missing or an empty directory.
fn put_in_place(from: &Path, to: &Path) -> io::Result<()> {
    let _ = fs::remove_dir(to);
    fs::rename(from, to)
}

impl SiteRepository for GixRepository {
    fn head(&self, branch: &BranchName) -> Result<Option<CommitId>, GitError> {
        branches::head(&self.repository, branch)
    }

    fn checked_out(&self) -> Result<Option<CheckedOut>, GitError> {
        branches::checked_out(&self.repository)
    }

    fn fetch(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        remote::fetch(self, source, branches, credentials)
    }

    fn remote_heads(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        remote::heads(self, source, branches, credentials)
    }

    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError> {
        branches::contains(&self.repository, descendant, ancestor)
    }

    fn holds(&self, commit: &CommitId) -> Result<bool, GitError> {
        history::holds(&self.repository, commit)
    }

    fn first_parents(&self, tip: &CommitId, until: &CommitId) -> Result<Vec<CommitId>, GitError> {
        history::first_parents(&self.repository, tip, until)
    }

    fn commits(&self, hidden: &[CommitId], tip: &CommitId) -> Result<Vec<CommitRecord>, GitError> {
        history::commits(&self.repository, hidden, tip)
    }

    fn changed_paths(&self, commit: &CommitId) -> Result<Vec<ChangedPath>, GitError> {
        history::changed_paths(&self.repository, commit)
    }

    fn verified(&self) -> Result<VerifiedRecord, GitError> {
        history::verified(self)
    }

    fn record_verified(&self, record: &VerifiedRecord) -> Result<(), GitError> {
        history::record_verified(self, record)
    }

    fn unfinished(&self) -> bool {
        history::unfinished(self)
    }

    fn finish(&self) -> Result<(), GitError> {
        history::finish(self)
    }

    fn move_branches(&self, moves: &[BranchMove]) -> Result<(), GitError> {
        branches::move_branches(self, moves)
    }

    fn update_working_copy(&self) -> Result<WorkingCopyUpdate, GitError> {
        working_copy::update(self)
    }

    fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>, GitError> {
        working_copy::uncommitted(self, under)
    }

    fn unfinished_update(&self) -> Result<Option<CommitId>, GitError> {
        Ok(working_copy::unfinished(self))
    }

    fn verify(
        &self,
        environments: &Environments,
        trusted: Option<&CommitId>,
        files: WorkingFiles,
    ) -> Result<IntegrityReport, GitError> {
        verify::verify(self, environments, trusted, files)
    }

    fn list(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
    ) -> Result<Vec<TreeEntry>, TreeReadError> {
        tree::list(&self.repository, commit, path)
    }

    fn read(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        limit: u64,
    ) -> Result<Vec<u8>, TreeReadError> {
        tree::read(&self.repository, &self.last, commit, path, limit)
    }

    fn beginning(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        most: usize,
    ) -> Result<Beginning, TreeReadError> {
        let file = tree::file(&self.repository, &self.last_begun, commit, path)?;
        beginning::beginning(&self.repository, &self.packs, file, most)
    }

    fn line(&self, tip: &CommitId, known: Option<&CommitId>) -> Result<Vec<LineCommit>, GitError> {
        history::line(&self.repository, tip, known)
    }

    fn changed_files(
        &self,
        commit: &CommitId,
        before: Option<&CommitId>,
        under: &[RepositoryPath],
    ) -> Result<Vec<FileChange>, GitError> {
        changes::changed_files(&self.repository, commit, before, under)
    }

    fn objects(
        &self,
        commit: &CommitId,
        paths: &[RepositoryPath],
    ) -> Result<Vec<Option<ObjectId>>, GitError> {
        let ids = paths.iter();
        ids.map(|path| tree::object(&self.repository, commit, path))
            .collect()
    }

    fn read_blob(&self, blob: &BlobId, limit: u64) -> Result<Vec<u8>, TreeReadError> {
        tree::read_blob(&self.repository, blob, limit)
    }
}
