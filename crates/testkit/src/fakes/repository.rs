//! In-memory fakes of the `SiteRepositories`, `SiteRepository`, and `RemoteCredentials` ports.
//!
//! Remotes and clones live in memory. A commit holds every file of its tree as a flat map from
//! path to kind and bytes, its parents, and its signature, so ancestry, reads, and the working copy behave as the
//! ports describe. Any operation can be told to fail once, as a broken disk or network would.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::repository::{
    Beginning, BranchMove, ChangedPath, CommitRecord, GitError, RemoteCredentials,
    SiteRepositories, SiteRepository, TreeReadError, WorkingFiles,
};
use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::policy::SigningKey;
use domain::repository::{
    BlobId, CheckedOut, CommitId, EntryKind, EnvironmentHead, FileChange, IntegrityProblem,
    IntegrityReport, LineCommit, ObjectId, ObjectKind, RepositoryPath, TreeEntry,
    UncommittedChange, VerifiedRecord, WorkingCopyUpdate,
};
use domain::secrets::SecretValue;

use super::FakeSignatures;

/// The files of a commit: path to kind and bytes.
type Files = BTreeMap<String, Entry>;

/// A file's kind and bytes.
type Entry = (EntryKind, Vec<u8>);

/// When a commit is made, unless told otherwise: the start of 2026, in seconds.
const COMMITTED: i64 = 1_767_225_600;

/// A commit in memory.
#[derive(Clone, Debug, Default)]
struct Commit {
    /// When it was committed, in seconds since the start of 1970.
    seconds: i64,
    parents: Vec<CommitId>,
    files: Files,
    /// Changed paths that cannot be part of a site.
    refused: Vec<String>,
    signature: Option<Vec<u8>>,
    payload: Vec<u8>,
}

/// How a [`FakeCommit`] is signed.
#[derive(Clone, Debug, Default)]
enum Signing {
    #[default]
    Unsigned,
    By(SigningKey),
    Raw(Vec<u8>),
}

/// A commit to make on a [`FakeRemote`]: unsigned and changing nothing, until told otherwise.
#[derive(Clone, Debug, Default)]
pub struct FakeCommit {
    files: Vec<(String, Option<Entry>)>,
    seconds: Option<i64>,
    refused: Vec<String>,
    signing: Signing,
    from: Option<Vec<CommitId>>,
    merged: Vec<CommitId>,
}

impl FakeCommit {
    /// Adds or replaces the file `path`.
    #[must_use]
    pub fn file(self, path: &str, content: &str) -> Self {
        self.entry(path, EntryKind::File, content.as_bytes())
    }

    /// Adds or replaces `path` with an entry of `kind` holding `content`.
    #[must_use]
    pub fn entry(mut self, path: &str, kind: EntryKind, content: &[u8]) -> Self {
        self.files
            .push((path.to_owned(), Some((kind, content.to_vec()))));
        self
    }

    /// Commits `seconds` after the start of 1970 instead of at the start of 2026.
    #[must_use]
    pub const fn at(mut self, seconds: i64) -> Self {
        self.seconds = Some(seconds);
        self
    }

    /// Removes the file `path`.
    #[must_use]
    pub fn without(mut self, path: &str) -> Self {
        self.files.push((path.to_owned(), None));
        self
    }

    /// Changes `path`, which cannot be part of a site.
    #[must_use]
    pub fn refused_path(mut self, path: &str) -> Self {
        self.refused.push(path.to_owned());
        self
    }

    /// Signs with `key`, as [`FakeSignatures`] accepts.
    #[must_use]
    pub fn signed_by(mut self, key: &SigningKey) -> Self {
        self.signing = Signing::By(key.clone());
        self
    }

    /// Carries `signature`, whatever it is.
    #[must_use]
    pub fn with_signature(mut self, signature: &[u8]) -> Self {
        self.signing = Signing::Raw(signature.to_vec());
        self
    }

    /// Starts from `parent` instead of the branch's commit; `None` starts a new history.
    #[must_use]
    pub fn from(mut self, parent: Option<&CommitId>) -> Self {
        self.from = Some(parent.into_iter().cloned().collect());
        self
    }

    /// Merges `commit` in, as another parent. Its files are added only if named.
    #[must_use]
    pub fn merging(mut self, commit: &CommitId) -> Self {
        self.merged.push(commit.clone());
        self
    }
}

/// A remote repository in memory.
#[derive(Debug, Default)]
struct Remote {
    branches: BTreeMap<BranchName, CommitId>,
    default: Option<BranchName>,
    token: Option<String>,
    unreachable: bool,
    slow: bool,
}

impl Remote {
    /// The commit of each of `branches`, if it has the branch.
    fn heads(&self, branches: &[BranchName]) -> Vec<(BranchName, Option<CommitId>)> {
        let head = |branch: &BranchName| (branch.clone(), self.branches.get(branch).cloned());
        branches.iter().map(head).collect()
    }
}

/// One clone in memory.
#[derive(Debug, Default)]
struct Local {
    new: bool,
    branches: BTreeMap<BranchName, CommitId>,
    tracking: BTreeMap<BranchName, CommitId>,
    head: Option<BranchName>,
    /// The commit the working copy holds, as the index would record it.
    index: Option<CommitId>,
    working: BTreeMap<String, Vec<u8>>,
    unfinished: Option<CommitId>,
    /// The commits fetched, which stay, with their histories, when no branch has them any more.
    fetched: BTreeSet<CommitId>,
    missing: BTreeSet<CommitId>,
    interrupt: bool,
    verified: VerifiedRecord,
}

impl Local {
    /// The branch the working copy holds and its commit.
    fn checked_out(&self) -> Option<CheckedOut> {
        self.head.clone().and_then(|branch| {
            self.branches.get(&branch).map(|commit| CheckedOut {
                branch,
                commit: commit.clone(),
            })
        })
    }
}

/// What the fakes share: commits, remotes, clones, scripted failures, and a call log.
#[derive(Debug, Default)]
struct World {
    commits: BTreeMap<CommitId, Commit>,
    made: u64,
    remotes: BTreeMap<String, Remote>,
    locals: BTreeMap<PathBuf, Local>,
    occupied: BTreeSet<PathBuf>,
    failures: BTreeMap<&'static str, GitError>,
    /// How many more calls succeed before one fails, and its error.
    scheduled: Option<(usize, GitError)>,
    /// The operation before which somebody else moves a branch of a clone to a commit.
    meddling: Option<(&'static str, PathBuf, BranchName, CommitId)>,
    calls: Vec<&'static str>,
}

impl World {
    /// A commit id never used before.
    fn fresh(&mut self) -> CommitId {
        self.made += 1;
        let mut bytes = [0xc0; 20];
        for (byte, value) in bytes.iter_mut().skip(12).zip(self.made.to_be_bytes()) {
            *byte = value;
        }
        CommitId::from_bytes(bytes)
    }

    /// Whether `ancestor` is `descendant` or in its history.
    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> bool {
        self.history(descendant).contains(ancestor)
    }

    /// `commit` and every commit in its history.
    fn history(&self, commit: &CommitId) -> BTreeSet<CommitId> {
        let mut found = BTreeSet::new();
        let mut pending = vec![commit.clone()];
        while let Some(commit) = pending.pop() {
            if found.insert(commit.clone()) {
                pending.extend(self.parents(&commit));
            }
        }
        found
    }

    /// The parents of `commit`; none for a commit not made here.
    fn parents(&self, commit: &CommitId) -> Vec<CommitId> {
        self.commits
            .get(commit)
            .map_or_default(|c| c.parents.clone())
    }

    /// The files of `commit`; none for a commit not made here.
    fn files(&self, commit: &CommitId) -> Files {
        self.commits.get(commit).map_or_default(|c| c.files.clone())
    }

    /// The commit `id`, which the clone at `path` must hold.
    fn held(&self, path: &Path, id: &CommitId) -> Result<&Commit, GitError> {
        let lost = self
            .locals
            .get(path)
            .is_some_and(|local| local.missing.contains(id));
        self.commits
            .get(id)
            .filter(|_| !lost)
            .ok_or_else(|| GitError::Damaged {
                reason: format!("commit {} is missing", id.short()),
            })
    }

    /// The files of `commit` as the working copy holds them.
    fn working(&self, commit: &CommitId) -> BTreeMap<String, Vec<u8>> {
        self.files(commit)
            .into_iter()
            .map(|(path, (_, bytes))| (path, bytes))
            .collect()
    }

    /// The clone at `path`.
    fn local(&mut self, path: &Path) -> Result<&mut Local, GitError> {
        self.locals
            .get_mut(path)
            .ok_or_else(|| GitError::NoRepository {
                path: path.to_path_buf(),
            })
    }

    /// The remote at `source`, after checking that it can be reached and that `credentials`
    /// open it.
    fn remote(
        &self,
        source: &RepositorySource,
        credentials: &impl RemoteCredentials,
    ) -> Result<&Remote, GitError> {
        let address = key(source);
        let remote = self
            .remotes
            .get(&address)
            .filter(|remote| !remote.unreachable)
            .ok_or_else(|| GitError::Unreachable {
                address: address.clone(),
                reason: "nothing answers there".to_owned(),
            })?;
        match &remote.token {
            None => Ok(remote),
            Some(expected) => credentials.token().and_then(|token| match token {
                Some(token) if token.expose() == expected.as_bytes() => Ok(remote),
                given => Err(GitError::CredentialsRefused {
                    address,
                    token_stored: given.is_some(),
                }),
            }),
        }
    }
}

/// The source's key in the fake's map of remotes.
fn key(source: &RepositorySource) -> String {
    match source {
        RepositorySource::Local(path) => path.display().to_string(),
        RepositorySource::Remote(address) => address.as_str().to_owned(),
    }
}

/// The shared state, locked, ignoring poisoning.
#[derive(Clone, Debug, Default)]
struct Shared(Arc<Mutex<World>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state, after logging `operation` and taking its scripted failure, if any.
    fn enter(&self, operation: &'static str) -> Result<MutexGuard<'_, World>, GitError> {
        let mut world = self.lock();
        world.calls.push(operation);
        if let Some((_, path, branch, commit)) = world.meddling.take_if(|(at, ..)| *at == operation)
            && let Some(local) = world.locals.get_mut(&path)
        {
            local.branches.insert(branch, commit);
        }
        match world.scheduled.take() {
            Some((0, error)) => return Err(error),
            later => world.scheduled = later.map(|(calls, error)| (calls - 1, error)),
        }
        world.failures.remove(operation).map_or(Ok(world), Err)
    }
}

/// In-memory site repositories: remotes to clone from and the clones made.
#[derive(Clone, Debug, Default)]
pub struct FakeRepositories {
    shared: Shared,
}

/// A handle on one fake remote, for building its history in tests.
#[derive(Clone, Debug)]
pub struct FakeRemote {
    shared: Shared,
    key: String,
}

impl FakeRepositories {
    /// The remote at `source`, created empty if it does not exist yet.
    #[must_use]
    pub fn remote(&self, source: &RepositorySource) -> FakeRemote {
        let key = key(source);
        self.shared.lock().remotes.entry(key.clone()).or_default();
        FakeRemote {
            shared: self.shared.clone(),
            key,
        }
    }

    /// Marks `path` as an existing directory that is neither empty nor a repository.
    pub fn occupy(&self, path: &Path) {
        self.shared.lock().occupied.insert(path.to_path_buf());
    }

    /// Makes the next call of `operation` fail with `error`. Operations are `open`, `clone`,
    /// `head`, `checked_out`, `fetch`, `remote_heads`, `finish`, `contains`, `holds`, `first_parents`, `commits`,
    /// `changed_paths`, `verified`, `record_verified`, `move_branches`, `update_working_copy`,
    /// `verify`, `list`, `read`, `line`, `changed_files`, and `read_blob`.
    pub fn fail(&self, operation: &'static str, error: GitError) {
        self.shared.lock().failures.insert(operation, error);
    }

    /// Makes the call after the next `calls` calls fail with `error`, whatever its operation.
    pub fn fail_after(&self, calls: usize, error: GitError) {
        self.shared.lock().scheduled = Some((calls, error));
    }

    /// Forgets the calls made so far.
    pub fn forget_calls(&self) {
        self.shared.lock().calls.clear();
    }

    /// The operations called so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<&'static str> {
        self.shared.lock().calls.clone()
    }

    /// A handle on the repository at `path`, whether or not one exists there.
    #[must_use]
    pub fn repository(&self, path: &Path) -> FakeRepository {
        FakeRepository {
            shared: self.shared.clone(),
            path: path.to_path_buf(),
        }
    }
}

impl FakeRemote {
    /// Commits `files` (added or replaced) on `branch`, which starts from the default branch's
    /// commit when it is new; the first branch committed to becomes the default. Returns the new
    /// commit.
    #[must_use]
    pub fn commit(&self, branch: &BranchName, files: &[(&str, &[u8])]) -> CommitId {
        let kinds: Vec<(&str, EntryKind, &[u8])> = files
            .iter()
            .map(|(path, bytes)| (*path, EntryKind::File, *bytes))
            .collect();
        self.commit_kinds(branch, &kinds)
    }

    /// As [`FakeRemote::commit`], with each file's kind.
    #[must_use]
    pub fn commit_kinds(
        &self,
        branch: &BranchName,
        files: &[(&str, EntryKind, &[u8])],
    ) -> CommitId {
        let mut world = self.shared.lock();
        let id = world.fresh();
        let remote = world.remotes.entry(self.key.clone()).or_default();
        let default = remote.default.get_or_insert_with(|| branch.clone()).clone();
        let parent = remote
            .branches
            .get(branch)
            .or_else(|| remote.branches.get(&default))
            .cloned();
        remote.branches.insert(branch.clone(), id.clone());
        let mut tree = parent.as_ref().map_or_default(|p| world.files(p));
        tree.extend(
            files
                .iter()
                .map(|(path, kind, bytes)| ((*path).to_owned(), (*kind, bytes.to_vec()))),
        );
        world.commits.insert(
            id.clone(),
            Commit {
                seconds: COMMITTED,
                parents: parent.into_iter().collect(),
                files: tree,
                payload: format!("commit {id}").into_bytes(),
                ..Commit::default()
            },
        );
        id
    }

    /// Makes `commit` on `branch`, which starts from the default branch's commit when it is new;
    /// the first branch committed to becomes the default. Returns the new commit.
    #[must_use]
    pub fn push(&self, branch: &BranchName, commit: FakeCommit) -> CommitId {
        let mut world = self.shared.lock();
        let id = world.fresh();
        let remote = world.remotes.entry(self.key.clone()).or_default();
        let default = remote.default.get_or_insert_with(|| branch.clone()).clone();
        let current = remote
            .branches
            .get(branch)
            .or_else(|| remote.branches.get(&default))
            .cloned();
        remote.branches.insert(branch.clone(), id.clone());
        let mut parents = commit.from.unwrap_or_else(|| current.into_iter().collect());
        let mut files = parents.first().map_or_default(|p| world.files(p));
        for (path, content) in commit.files {
            match content {
                Some(entry) => files.insert(path, entry),
                None => files.remove(&path),
            };
        }
        parents.extend(commit.merged);
        let payload = format!("commit {id}").into_bytes();
        let signature = match commit.signing {
            Signing::Unsigned => None,
            Signing::By(key) => Some(FakeSignatures::sign(&key, &payload)),
            Signing::Raw(bytes) => Some(bytes),
        };
        world.commits.insert(
            id.clone(),
            Commit {
                seconds: commit.seconds.unwrap_or(COMMITTED),
                parents,
                files,
                refused: commit.refused,
                signature,
                payload,
            },
        );
        id
    }

    /// Removes `branch`.
    pub fn remove(&self, branch: &BranchName) {
        let mut world = self.shared.lock();
        let remote = world.remotes.get_mut(&self.key);
        remote.map(|remote| remote.branches.remove(branch));
    }

    /// The commit of `branch`, if the remote has it.
    #[must_use]
    pub fn head(&self, branch: &BranchName) -> Option<CommitId> {
        self.shared
            .lock()
            .remotes
            .get(&self.key)
            .and_then(|remote| remote.branches.get(branch).cloned())
    }

    /// Replaces the last commit of `branch` with a new one holding the same files, as
    /// `git commit --amend` would, so the old commit is no longer in the branch's history.
    #[must_use]
    pub fn rewrite(&self, branch: &BranchName) -> CommitId {
        let mut world = self.shared.lock();
        let id = world.fresh();
        let remote = world.remotes.entry(self.key.clone()).or_default();
        let old = remote.branches.insert(branch.clone(), id.clone());
        let commit = old
            .and_then(|old| world.commits.get(&old).cloned())
            .unwrap_or_default();
        world.commits.insert(id.clone(), commit);
        id
    }

    /// Requires `token` from every client.
    pub fn require_token(&self, token: &str) {
        let mut world = self.shared.lock();
        world.remotes.entry(self.key.clone()).or_default().token = Some(token.to_owned());
    }

    /// Makes the remote send its commits too slowly, or as fast as it should again.
    pub fn set_slow(&self, slow: bool) {
        let mut world = self.shared.lock();
        world.remotes.entry(self.key.clone()).or_default().slow = slow;
    }

    /// Makes the remote unreachable, or reachable again.
    pub fn set_unreachable(&self, unreachable: bool) {
        let mut world = self.shared.lock();
        world
            .remotes
            .entry(self.key.clone())
            .or_default()
            .unreachable = unreachable;
    }
}

impl SiteRepositories for FakeRepositories {
    type Repository = FakeRepository;

    fn open(&self, path: &Path) -> Result<Option<FakeRepository>, GitError> {
        self.shared.enter("open").map(|world| {
            world
                .locals
                .contains_key(path)
                .then(|| self.repository(path))
        })
    }

    fn clone_from(
        &self,
        source: &RepositorySource,
        path: &Path,
        start: &CommitId,
        credentials: &impl RemoteCredentials,
    ) -> Result<FakeRepository, GitError> {
        self.shared.enter("clone").and_then(|mut world| {
            if world.occupied.contains(path) || world.locals.contains_key(path) {
                return Err(GitError::DestinationNotEmpty {
                    path: path.to_path_buf(),
                });
            }
            let default = world.remote(source, credentials).map(|remote| {
                remote.default.clone().and_then(|branch| {
                    remote
                        .branches
                        .get(&branch)
                        .map(|commit| (branch, commit.clone()))
                })
            })?;
            let (branch, commit) = default
                .filter(|(_, commit)| world.contains(commit, start))
                .ok_or_else(|| GitError::TrustedCommitMissing {
                    commit: start.clone(),
                })?;
            let local = Local {
                new: true,
                working: world.working(start),
                tracking: BTreeMap::from([(branch.clone(), commit.clone())]),
                fetched: BTreeSet::from([commit]),
                branches: BTreeMap::from([(branch.clone(), start.clone())]),
                head: Some(branch),
                index: Some(start.clone()),
                ..Local::default()
            };
            world.locals.insert(path.to_path_buf(), local);
            Ok(self.repository(path))
        })
    }
}

/// One clone in memory.
#[derive(Clone, Debug)]
pub struct FakeRepository {
    shared: Shared,
    path: PathBuf,
}

impl FakeRepository {
    /// Replaces a file of the working copy, as an operator's edit would; `None` deletes it.
    pub fn edit(&self, path: &str, content: Option<&[u8]>) {
        let mut world = self.shared.lock();
        if let Ok(local) = world.local(&self.path) {
            match content {
                Some(bytes) => local.working.insert(path.to_owned(), bytes.to_vec()),
                None => local.working.remove(path),
            };
        }
    }

    /// The working copy's files.
    #[must_use]
    pub fn working_copy(&self) -> BTreeMap<String, Vec<u8>> {
        let mut world = self.shared.lock();
        world
            .local(&self.path)
            .map_or_default(|local| local.working.clone())
    }

    /// Has somebody else move `branch` of this clone to `commit`, just before the next call of `operation`.
    pub fn move_before(&self, operation: &'static str, branch: &BranchName, commit: &CommitId) {
        let meddling = (operation, self.path.clone(), branch.clone(), commit.clone());
        self.shared.lock().meddling = Some(meddling);
    }

    /// Marks `commit` as missing from this clone's objects.
    pub fn lose(&self, commit: &CommitId) {
        let mut world = self.shared.lock();
        if let Ok(local) = world.local(&self.path) {
            local.missing.insert(commit.clone());
        }
    }

    /// Makes the next working-copy update stop after its first file, as a crash would.
    pub fn interrupt_next_update(&self) {
        let mut world = self.shared.lock();
        if let Ok(local) = world.local(&self.path) {
            local.interrupt = true;
        }
    }
    /// Leaves nothing checked out, as when `HEAD` names a branch the clone does not have.
    pub fn detach(&self) {
        let mut world = self.shared.lock();
        if let Ok(local) = world.local(&self.path) {
            local.head = None;
        }
    }
}

/// The id the fake gives a file holding `bytes`.
fn blob_id(bytes: &[u8]) -> BlobId {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let mut id = [0xb1; 20];
    for (byte, value) in id.iter_mut().skip(12).zip(hasher.finish().to_be_bytes()) {
        *byte = value;
    }
    BlobId::from_bytes(id)
}

/// Whether `name` is under one of `under`.
fn under_one(name: &str, under: &[RepositoryPath]) -> bool {
    under.iter().any(|path| {
        let path = path.as_str();
        path.is_empty()
            || name == path
            || name
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The bytes of the file `name` in `files`; `None` for a link, a submodule, and no file.
fn bytes_of<'a>(files: &'a Files, name: &str) -> Option<&'a Vec<u8>> {
    files
        .get(name)
        .filter(|(kind, _)| matches!(kind, EntryKind::File | EntryKind::ExecutableFile))
        .map(|(_, bytes)| bytes)
}

/// What `path` is in `files`.
fn entry(files: &Files, path: &RepositoryPath) -> Option<EntryKind> {
    let prefix = format!("{}/", path.as_str());
    if path.is_root() || files.keys().any(|name| name.starts_with(&prefix)) {
        Some(EntryKind::Directory)
    } else {
        files.get(path.as_str()).map(|(kind, _)| *kind)
    }
}

/// The entries directly inside `path` among `files`, sorted by name.
fn children(files: &Files, path: &RepositoryPath) -> Vec<TreeEntry> {
    let prefix = if path.is_root() {
        String::new()
    } else {
        format!("{}/", path.as_str())
    };
    let entries: BTreeMap<String, EntryKind> = files
        .iter()
        .filter_map(|(name, (kind, _))| {
            name.strip_prefix(&prefix)
                .map(|rest| match rest.split_once('/') {
                    Some((directory, _)) => (directory.to_owned(), EntryKind::Directory),
                    None => (rest.to_owned(), *kind),
                })
        })
        .collect();
    entries
        .into_iter()
        .map(|(name, kind)| TreeEntry { name, kind })
        .collect()
}

/// The problems of the working copy of `local` against the commit it holds.
fn working_copy_problems(world: &World, local: &Local) -> Vec<IntegrityProblem> {
    let held = local
        .index
        .as_ref()
        .map_or_default(|commit| world.working(commit));
    held.iter()
        .filter_map(|(name, bytes)| match local.working.get(name) {
            None => Some(IntegrityProblem::MissingFile { path: name.clone() }),
            Some(found) if found != bytes => {
                Some(IntegrityProblem::ChangedFile { path: name.clone() })
            }
            Some(_) => None,
        })
        .chain(
            local
                .unfinished
                .clone()
                .map(|target| IntegrityProblem::UnfinishedUpdate { target }),
        )
        .collect()
}

/// Whether the working-copy file `name` is under one of `under` and no part of its path starts
/// with `.`.
fn watched(name: &str, under: &[RepositoryPath]) -> bool {
    under_one(name, under) && !name.split('/').any(|part| part.starts_with('.'))
}

/// The uncommitted changes of `local` under `under`.
fn uncommitted_changes(
    world: &World,
    local: &Local,
    under: &[RepositoryPath],
) -> Vec<UncommittedChange> {
    let held = local
        .index
        .as_ref()
        .map_or_default(|commit| world.working(commit));
    let tracked = held.iter().filter_map(|(name, bytes)| {
        let path = name.clone();
        match local.working.get(name) {
            None => Some(UncommittedChange::Missing { path }),
            Some(found) if found != bytes => Some(UncommittedChange::Changed { path }),
            Some(_) => None,
        }
    });
    let added = local
        .working
        .keys()
        .filter(|name| !held.contains_key(*name))
        .map(|name| UncommittedChange::Added { path: name.clone() });
    let mut changes: Vec<UncommittedChange> = tracked
        .chain(added)
        .filter(|change| watched(change.path(), under))
        .collect();
    changes.sort();
    changes
}

impl SiteRepository for FakeRepository {
    fn head(&self, branch: &BranchName) -> Result<Option<CommitId>, GitError> {
        self.shared.enter("head").and_then(|mut world| {
            world
                .local(&self.path)
                .map(|local| local.branches.get(branch).cloned())
        })
    }

    fn checked_out(&self) -> Result<Option<CheckedOut>, GitError> {
        self.shared
            .enter("checked_out")
            .and_then(|mut world| world.local(&self.path).map(|local| local.checked_out()))
    }

    fn fetch(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        self.shared.enter("fetch").and_then(|mut world| {
            let fetched: Vec<(BranchName, Option<CommitId>)> =
                world.remote(source, credentials).and_then(|remote| {
                    if remote.slow {
                        return Err(GitError::TooSlow {
                            address: key(source),
                            limit: Duration::from_mins(10),
                        });
                    }
                    Ok(remote.heads(branches))
                })?;
            world.local(&self.path).map(|local| {
                local
                    .fetched
                    .extend(fetched.iter().filter_map(|(_, commit)| commit.clone()));
                local.tracking.extend(
                    fetched
                        .iter()
                        .filter_map(|(branch, commit)| Some((branch.clone(), commit.clone()?))),
                );
                fetched
            })
        })
    }

    fn remote_heads(
        &self,
        source: &RepositorySource,
        branches: &[BranchName],
        credentials: &impl RemoteCredentials,
    ) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
        self.shared.enter("remote_heads").and_then(|world| {
            { world.remote(source, credentials) }.map(|remote| remote.heads(branches))
        })
    }

    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError> {
        self.shared
            .enter("contains")
            .map(|world| world.contains(descendant, ancestor))
    }

    fn unfinished(&self) -> bool {
        let mut world = self.shared.lock();
        world.local(&self.path).is_ok_and(|local| local.new)
    }

    fn finish(&self) -> Result<(), GitError> {
        { self.shared.enter("finish") }
            .and_then(|mut world| world.local(&self.path).map(|local| local.new = false))
    }

    fn move_branches(&self, moves: &[BranchMove]) -> Result<(), GitError> {
        self.shared.enter("move_branches").and_then(|mut world| {
            let local = world.local(&self.path)?;
            if let Some(stale) = moves
                .iter()
                .find(|m| local.branches.get(&m.branch) != m.from.as_ref())
            {
                Err(GitError::Damaged {
                    reason: format!("branch `{}` moved during the pull", stale.branch.as_str()),
                })
            } else {
                local
                    .branches
                    .extend(moves.iter().map(|m| (m.branch.clone(), m.to.clone())));
                Ok(())
            }
        })
    }

    fn update_working_copy(&self) -> Result<WorkingCopyUpdate, GitError> {
        self.shared
            .enter("update_working_copy")
            .and_then(|mut world| {
                let local = world.local(&self.path)?;
                let target = local.checked_out().map(|held| held.commit);
                let index = local.index.clone();
                let unfinished = local.unfinished.clone();
                let interrupt = local.interrupt;
                let working = local.working.clone();
                let Some(target) =
                    target.filter(|target| unfinished.is_some() || index.as_ref() != Some(target))
                else {
                    return Ok(WorkingCopyUpdate::Unchanged);
                };
                let wanted = world.working(&target);
                let changed: Vec<String> = index
                    .as_ref()
                    .map_or_default(|commit| world.working(commit))
                    .into_iter()
                    .filter(|(name, bytes)| working.get(name) != Some(bytes))
                    .map(|(name, _)| name)
                    .collect();
                let path = self.path.clone();
                world.local(&self.path).and_then(|local| {
                    if unfinished.is_none() && !changed.is_empty() {
                        Err(GitError::WorkingCopyChanged { paths: changed })
                    } else if interrupt {
                        local.interrupt = false;
                        local.unfinished = Some(target);
                        local.working.extend(wanted.into_iter().take(1));
                        Err(GitError::Io {
                            path,
                            reason: "the update was interrupted".to_owned(),
                        })
                    } else {
                        local.working = wanted;
                        local.index = Some(target.clone());
                        local.unfinished = None;
                        Ok(match unfinished {
                            Some(_) => WorkingCopyUpdate::Finished { to: target },
                            None => WorkingCopyUpdate::Updated {
                                from: index,
                                to: target,
                            },
                        })
                    }
                })
            })
    }

    fn holds(&self, commit: &CommitId) -> Result<bool, GitError> {
        self.shared.enter("holds").and_then(|mut world| {
            world
                .local(&self.path)
                .map(|local| (local.missing.contains(commit), local.fetched.clone()))
                .map(|(missing, tips)| {
                    !missing && tips.iter().any(|tip| world.contains(tip, commit))
                })
        })
    }

    fn first_parents(&self, tip: &CommitId, until: &CommitId) -> Result<Vec<CommitId>, GitError> {
        self.shared.enter("first_parents").map(|world| {
            std::iter::successors(Some(tip.clone()), |commit| {
                (commit != until)
                    .then(|| world.parents(commit).into_iter().next())
                    .flatten()
            })
            .collect()
        })
    }

    fn commits(&self, hidden: &[CommitId], tip: &CommitId) -> Result<Vec<CommitRecord>, GitError> {
        self.shared.enter("commits").map(|world| {
            let known: BTreeSet<CommitId> = hidden
                .iter()
                .flat_map(|commit| world.history(commit))
                .collect();
            world
                .history(tip)
                .difference(&known)
                .filter_map(|id| {
                    world.commits.get(id).map(|commit| CommitRecord {
                        id: id.clone(),
                        parents: commit.parents.clone(),
                        signature: commit.signature.clone(),
                        payload: commit.payload.clone(),
                    })
                })
                .collect()
        })
    }

    fn changed_paths(&self, commit: &CommitId) -> Result<Vec<ChangedPath>, GitError> {
        self.shared.enter("changed_paths").map(|world| {
            let after = world.files(commit);
            let before = world
                .parents(commit)
                .first()
                .map_or_default(|parent| world.files(parent));
            let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
            let refused = world
                .commits
                .get(commit)
                .map_or_default(|c| c.refused.clone());
            names
                .into_iter()
                .filter(|name| before.get(*name) != after.get(*name))
                .map(|name| {
                    RepositoryPath::new(name.as_str())
                        .map_or_else(|_| ChangedPath::Refused(name.clone()), ChangedPath::Valid)
                })
                .chain(refused.into_iter().map(ChangedPath::Refused))
                .collect()
        })
    }

    fn verified(&self) -> Result<VerifiedRecord, GitError> {
        self.shared
            .enter("verified")
            .and_then(|mut world| world.local(&self.path).map(|local| local.verified.clone()))
    }

    fn record_verified(&self, record: &VerifiedRecord) -> Result<(), GitError> {
        self.shared.enter("record_verified").and_then(|mut world| {
            world
                .local(&self.path)
                .map(|local| local.verified = record.clone())
        })
    }

    fn verify(
        &self,
        environments: &Environments,
        trusted: Option<&CommitId>,
        _: WorkingFiles,
    ) -> Result<IntegrityReport, GitError> {
        self.shared.enter("verify").and_then(|world| {
            let local = world
                .locals
                .get(&self.path)
                .ok_or_else(|| GitError::NoRepository {
                    path: self.path.clone(),
                })?;
            let heads: Vec<EnvironmentHead> = environments
                .iter()
                .map(|(environment, branch)| EnvironmentHead {
                    environment: environment.clone(),
                    branch: branch.clone(),
                    commit: local.branches.get(branch).cloned(),
                })
                .collect();
            let history = heads.iter().flat_map(|head| match &head.commit {
                None => vec![IntegrityProblem::MissingBranch {
                    environment: head.environment.clone(),
                    branch: head.branch.clone(),
                }],
                Some(commit) => local
                    .missing
                    .iter()
                    .filter(|lost| world.contains(commit, lost))
                    .map(|lost| IntegrityProblem::MissingObject {
                        environment: head.environment.clone(),
                        object: lost.object().clone(),
                        kind: ObjectKind::Commit,
                    })
                    .collect(),
            });
            let unverified = heads.iter().filter_map(|head| {
                head.commit
                    .as_ref()
                    .filter(|commit| {
                        !trusted
                            .into_iter()
                            .chain(local.verified.get(&head.branch))
                            .any(|known| world.contains(known, commit))
                    })
                    .map(|commit| IntegrityProblem::UnverifiedBranch {
                        environment: head.environment.clone(),
                        branch: head.branch.clone(),
                        commit: commit.clone(),
                    })
            });
            let problems = history
                .chain(unverified)
                .chain(working_copy_problems(&world, local))
                .collect();
            Ok(IntegrityReport {
                checked_out: local.checked_out(),
                heads,
                problems,
            })
        })
    }

    fn uncommitted(&self, under: &[RepositoryPath]) -> Result<Vec<UncommittedChange>, GitError> {
        self.shared.enter("uncommitted").and_then(|world| {
            let local = world
                .locals
                .get(&self.path)
                .ok_or_else(|| GitError::NoRepository {
                    path: self.path.clone(),
                })?;
            Ok(uncommitted_changes(&world, local, under))
        })
    }

    fn unfinished_update(&self) -> Result<Option<CommitId>, GitError> {
        self.shared
            .enter("unfinished_update")
            .and_then(|mut world| {
                world
                    .local(&self.path)
                    .map(|local| local.unfinished.clone())
            })
    }

    fn list(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
    ) -> Result<Vec<TreeEntry>, TreeReadError> {
        let world = self.shared.enter("list")?;
        let files = world.files(commit);
        match entry(&files, path) {
            None => Err(TreeReadError::NotFound),
            Some(EntryKind::Directory) => Ok(children(&files, path)),
            Some(kind) => Err(TreeReadError::NotADirectory(kind)),
        }
    }

    fn read(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        limit: u64,
    ) -> Result<Vec<u8>, TreeReadError> {
        let world = self.shared.enter("read")?;
        let files = world.files(commit);
        match (entry(&files, path), files.get(path.as_str())) {
            (None, _) => Err(TreeReadError::NotFound),
            (Some(EntryKind::File | EntryKind::ExecutableFile), Some((_, bytes))) => {
                let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                if size > limit {
                    Err(TreeReadError::TooLarge { size })
                } else {
                    Ok(bytes.clone())
                }
            }
            (Some(kind), _) => Err(TreeReadError::NotAFile(kind)),
        }
    }

    fn beginning(
        &self,
        commit: &CommitId,
        path: &RepositoryPath,
        most: usize,
    ) -> Result<Beginning, TreeReadError> {
        let bytes = self.read(commit, path, u64::MAX)?;
        Ok(Beginning::of(bytes, most))
    }

    fn line(&self, tip: &CommitId, known: Option<&CommitId>) -> Result<Vec<LineCommit>, GitError> {
        self.shared.enter("line").and_then(|world| {
            let mut line = Vec::new();
            let mut next = Some(tip.clone());
            while let Some(id) = next {
                let commit = world.held(&self.path, &id)?;
                let parent = commit.parents.first().cloned();
                next = parent.filter(|_| known != Some(&id));
                line.push(LineCommit::new(id, commit.seconds));
            }
            line.reverse();
            Ok(line)
        })
    }

    fn changed_files(
        &self,
        commit: &CommitId,
        before: Option<&CommitId>,
        under: &[RepositoryPath],
    ) -> Result<Vec<FileChange>, GitError> {
        self.shared.enter("changed_files").and_then(|world| {
            let none = Files::new();
            let was = before
                .map(|before| world.held(&self.path, before))
                .transpose()?
                .map_or(&none, |commit| &commit.files);
            let is = &world.held(&self.path, commit)?.files;
            let names: BTreeSet<&String> = was.keys().chain(is.keys()).collect();
            let mut changes: Vec<FileChange> = names
                .into_iter()
                .filter(|name| under_one(name, under))
                .map(|name| (name, bytes_of(was, name), bytes_of(is, name)))
                .filter(|(_, was, is)| was != is)
                .filter_map(|(name, was, is)| {
                    RepositoryPath::new(name.as_str())
                        .ok()
                        .map(|path| FileChange {
                            path,
                            was: was.map(|bytes| blob_id(bytes)),
                            is: is.map(|bytes| blob_id(bytes)),
                        })
                })
                .collect();
            changes.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(changes)
        })
    }

    fn objects(
        &self,
        commit: &CommitId,
        paths: &[RepositoryPath],
    ) -> Result<Vec<Option<ObjectId>>, GitError> {
        self.shared.enter("objects").and_then(|world| {
            let files = &world.held(&self.path, commit)?.files;
            let of = |path: &RepositoryPath| {
                let under = std::slice::from_ref(path);
                let all = files.iter().filter(|(name, _)| under_one(name, under));
                // What is in a folder is named by its place there, wherever that is.
                let all: Vec<_> = all
                    .map(|(name, file)| (name.strip_prefix(path.as_str()), file))
                    .collect();
                let id = blob_id(format!("{all:?}").as_bytes());
                (!all.is_empty()).then(|| ObjectId::from_bytes(*id.as_bytes()))
            };
            Ok(paths.iter().map(of).collect())
        })
    }

    fn read_blob(&self, blob: &BlobId, limit: u64) -> Result<Vec<u8>, TreeReadError> {
        let world = self.shared.enter("read_blob")?;
        let bytes = world
            .commits
            .values()
            .flat_map(|commit| commit.files.values())
            .map(|(_, bytes)| bytes)
            .find(|bytes| blob_id(bytes) == *blob)
            .ok_or_else(|| GitError::Damaged {
                reason: format!("blob {blob} is missing"),
            })?;
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if size > limit {
            Err(TreeReadError::TooLarge { size })
        } else {
            Ok(bytes.clone())
        }
    }
}

/// Credentials in memory: a token or none, a failure to read it, and how often it was asked for.
#[derive(Debug, Default)]
pub struct FakeCredentials {
    token: Option<String>,
    error: Option<GitError>,
    asked: Cell<usize>,
}

impl FakeCredentials {
    /// Credentials holding `token`.
    #[must_use]
    pub fn with_token(token: &str) -> Self {
        Self {
            token: Some(token.to_owned()),
            ..Self::default()
        }
    }

    /// Credentials whose reading fails with `error`.
    #[must_use]
    pub fn failing(error: GitError) -> Self {
        Self {
            error: Some(error),
            ..Self::default()
        }
    }

    /// How many times the token was asked for.
    #[must_use]
    pub fn asked(&self) -> usize {
        self.asked.get()
    }
}

impl RemoteCredentials for FakeCredentials {
    fn token(&self) -> Result<Option<SecretValue>, GitError> {
        self.asked.set(self.asked.get() + 1);
        match (&self.error, &self.token) {
            (Some(error), _) => Err(error.clone()),
            (None, token) => Ok(token
                .as_ref()
                .and_then(|token| SecretValue::new(token.as_bytes().to_vec()).ok())),
        }
    }
}
