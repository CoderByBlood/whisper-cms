//! In-memory fakes of the `SiteRepositories`, `SiteRepository`, and `RemoteCredentials` ports.
//!
//! Remotes and clones live in memory. A commit holds every file of its tree as a flat map from
//! path to kind and bytes, and its parent, so ancestry, reads, and the working copy behave as the
//! ports describe. Any operation can be told to fail once, as a broken disk or network would.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use application::repository::{
    BranchMove, GitError, RemoteCredentials, SiteRepositories, SiteRepository, TreeReadError,
};
use domain::configuration::{BranchName, Environments, RepositorySource};
use domain::repository::{
    CheckedOut, CommitId, EntryKind, EnvironmentHead, IntegrityProblem, IntegrityReport,
    ObjectKind, RepositoryPath, TreeEntry, WorkingCopyUpdate,
};
use domain::secrets::SecretValue;

/// The files of a commit: path to kind and bytes.
type Files = BTreeMap<String, (EntryKind, Vec<u8>)>;

/// A commit in memory.
#[derive(Clone, Debug, Default)]
struct Commit {
    parent: Option<CommitId>,
    files: Files,
}

/// A remote repository in memory.
#[derive(Debug, Default)]
struct Remote {
    branches: BTreeMap<BranchName, CommitId>,
    default: Option<BranchName>,
    token: Option<String>,
    unreachable: bool,
}

/// One clone in memory.
#[derive(Debug, Default)]
struct Local {
    branches: BTreeMap<BranchName, CommitId>,
    tracking: BTreeMap<BranchName, CommitId>,
    head: Option<BranchName>,
    /// The commit the working copy holds, as the index would record it.
    index: Option<CommitId>,
    working: BTreeMap<String, Vec<u8>>,
    unfinished: Option<CommitId>,
    missing: BTreeSet<CommitId>,
    interrupt: bool,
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
        std::iter::successors(Some(descendant.clone()), |commit| {
            self.commits.get(commit).and_then(|c| c.parent.clone())
        })
        .any(|commit| &commit == ancestor)
    }

    /// The files of `commit`; none for a commit not made here.
    fn files(&self, commit: &CommitId) -> Files {
        self.commits.get(commit).map_or_default(|c| c.files.clone())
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
    /// `head`, `checked_out`, `fetch`, `contains`, `move_branches`, `update_working_copy`,
    /// `verify`, `list`, and `read`.
    pub fn fail(&self, operation: &'static str, error: GitError) {
        self.shared.lock().failures.insert(operation, error);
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
                parent,
                files: tree,
            },
        );
        id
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
            let local = default.map_or_else(Local::default, |(branch, commit)| Local {
                working: world.working(&commit),
                tracking: BTreeMap::from([(branch.clone(), commit.clone())]),
                branches: BTreeMap::from([(branch.clone(), commit.clone())]),
                head: Some(branch),
                index: Some(commit),
                ..Local::default()
            });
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
                world.remote(source, credentials).map(|remote| {
                    branches
                        .iter()
                        .map(|branch| (branch.clone(), remote.branches.get(branch).cloned()))
                        .collect()
                })?;
            world.local(&self.path).map(|local| {
                local.tracking.extend(
                    fetched
                        .iter()
                        .filter_map(|(branch, commit)| Some((branch.clone(), commit.clone()?))),
                );
                fetched
            })
        })
    }

    fn contains(&self, descendant: &CommitId, ancestor: &CommitId) -> Result<bool, GitError> {
        self.shared
            .enter("contains")
            .map(|world| world.contains(descendant, ancestor))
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

    fn verify(&self, environments: &Environments) -> Result<IntegrityReport, GitError> {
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
            let problems = history
                .chain(working_copy_problems(&world, local))
                .collect();
            Ok(IntegrityReport {
                checked_out: local.checked_out(),
                heads,
                problems,
            })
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
