//! The conformance suites of the `SiteRepositories` and `SiteRepository` ports
//! (specs/007-git-repository-access/contracts/library-api.md).
//!
//! The suites drive an implementation through a [`RepositoryFixture`], which builds history on a
//! source repository and edits a clone's working copy the way that implementation can: in memory
//! for the fake, with Git itself for the adapter.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::repository::{
    BranchMove, GitError, SiteRepositories, SiteRepository, TreeReadError,
};
use domain::configuration::{
    BranchName, EnvironmentName, Environments, InvalidValue, RepositorySource,
};
use domain::repository::{
    CheckedOut, CommitId, EntryKind, IntegrityProblem, RepositoryPath, TreeEntry, WorkingCopyUpdate,
};

use super::verdict;
use crate::fakes::FakeCredentials;

/// What a suite needs from the implementation under test.
pub trait RepositoryFixture {
    /// The implementation under test.
    type Repositories: SiteRepositories;

    /// The implementation under test.
    fn repositories(&self) -> &Self::Repositories;

    /// The source repository to clone and pull from. Its first branch committed to is its
    /// default branch.
    fn source(&self) -> RepositorySource;

    /// Commits `files` (added or replaced) on the source's `branch`, which starts from the
    /// default branch when it is new, and returns the commit.
    ///
    /// # Errors
    ///
    /// A message when the commit cannot be made.
    fn commit(&self, branch: &BranchName, files: &[(&str, &[u8])]) -> Result<CommitId, String>;

    /// Replaces the last commit of the source's `branch` with a new one, rewriting its history,
    /// and returns the new commit.
    ///
    /// # Errors
    ///
    /// A message when the history cannot be rewritten.
    fn rewrite(&self, branch: &BranchName) -> Result<CommitId, String>;

    /// A path named `name` that does not exist yet.
    fn destination(&self, name: &str) -> PathBuf;

    /// A path named `name` holding a directory that is neither empty nor a repository.
    ///
    /// # Errors
    ///
    /// A message when it cannot be made.
    fn occupy(&self, name: &str) -> Result<PathBuf, String>;

    /// Replaces the working-copy file `path` of the clone at `clone` with `content`, as an
    /// operator's edit would.
    ///
    /// # Errors
    ///
    /// A message when the file cannot be written.
    fn edit(&self, clone: &Path, path: &str, content: &[u8]) -> Result<(), String>;
}

/// The branch and environment names the suites use: `main` (environment `production`, the
/// source's default branch), `staging` (environment `staging`), and `absent`, which the source
/// never has.
#[derive(Clone, Debug)]
pub struct Names {
    /// `main`.
    pub main: BranchName,
    /// `staging`.
    pub staging: BranchName,
    /// `absent`.
    pub absent: BranchName,
    /// `production` on `main` and `staging` on `staging`.
    pub environments: Environments,
}

impl Names {
    /// The names.
    ///
    /// # Errors
    ///
    /// None in practice: every name is valid.
    pub fn new() -> Result<Self, InvalidValue> {
        BranchName::new("main").and_then(|main| {
            BranchName::new("staging").and_then(|staging| {
                BranchName::new("absent").and_then(|absent| {
                    EnvironmentName::new("production").and_then(|production| {
                        EnvironmentName::new("staging").and_then(|stage| {
                            Environments::new(BTreeMap::from([
                                (production, main.clone()),
                                (stage, staging.clone()),
                            ]))
                            .map(|environments| Self {
                                main,
                                staging,
                                absent,
                                environments,
                            })
                        })
                    })
                })
            })
        })
    }
}

/// Checks opening and cloning: nothing is opened where no repository is; a destination that is
/// not empty is refused; a clone checks out the source's default branch at its commit and can
/// be opened afterwards; a source that cannot be reached is reported.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_repositories(fixture: &impl RepositoryFixture, names: &Names) -> Result<(), String> {
    let repositories = fixture.repositories();
    let source = fixture.source();
    let credentials = FakeCredentials::default();
    let first = fixture
        .commit(&names.main, &[("site.toml", b"title = 1\n")])
        .ok();
    let destination = fixture.destination("clone");
    let nothing_before = matches!(repositories.open(&destination), Ok(None));
    let occupied = fixture.occupy("occupied").ok();
    let refused = occupied.as_ref().is_some_and(|path| {
        matches!(
            repositories.clone_from(&source, path, &credentials),
            Err(GitError::DestinationNotEmpty { path: refused }) if &refused == path
        )
    });
    let missing = RepositorySource::Local(fixture.destination("no-such-source"));
    let unreachable_destination = fixture.destination("from-nowhere");
    let unreachable = matches!(
        repositories.clone_from(&missing, &unreachable_destination, &credentials),
        Err(GitError::Unreachable { .. })
    ) && matches!(repositories.open(&unreachable_destination), Ok(None));
    let clone = repositories
        .clone_from(&source, &destination, &credentials)
        .ok();
    let expected = first.map(|commit| CheckedOut {
        branch: names.main.clone(),
        commit,
    });
    let checked_out = clone
        .as_ref()
        .and_then(|clone| clone.checked_out().ok().flatten())
        == expected;
    let head = clone
        .as_ref()
        .and_then(|clone| clone.head(&names.main).ok().flatten())
        == expected.map(|expected| expected.commit);
    let reopened = matches!(repositories.open(&destination), Ok(Some(_)));
    verdict(
        "SiteRepositories",
        [
            (
                nothing_before,
                "opening where there is no repository must give none",
            ),
            (
                refused,
                "cloning into a directory that is not empty must fail with an error naming it",
            ),
            (
                unreachable,
                "cloning from a source that does not exist must fail as unreachable and leave \
                 nothing behind",
            ),
            (
                checked_out,
                "a clone must check out the source's default branch at its commit",
            ),
            (
                head,
                "a clone must have the default branch at the source's commit",
            ),
            (reopened, "a clone must open afterwards"),
        ],
    )
}

/// The path `text`, which the suites write correctly.
fn path(text: &str) -> Option<RepositoryPath> {
    if text.is_empty() {
        Some(RepositoryPath::root())
    } else {
        RepositoryPath::new(text).ok()
    }
}

/// A clone under test, with shorthand for the operations the suite repeats.
struct Session<'a, F: RepositoryFixture> {
    fixture: &'a F,
    names: &'a Names,
    source: RepositorySource,
    destination: PathBuf,
    credentials: FakeCredentials,
    clone: Option<<F::Repositories as SiteRepositories>::Repository>,
}

impl<F: RepositoryFixture> Session<'_, F> {
    fn head(&self, branch: &BranchName) -> Option<CommitId> {
        self.clone
            .as_ref()
            .and_then(|clone| clone.head(branch).ok().flatten())
    }

    fn fetch(&self, branches: &[BranchName]) -> Option<Vec<(BranchName, Option<CommitId>)>> {
        self.clone
            .as_ref()
            .and_then(|clone| clone.fetch(&self.source, branches, &self.credentials).ok())
    }

    fn contains(&self, descendant: Option<&CommitId>, ancestor: Option<&CommitId>) -> Option<bool> {
        self.clone
            .as_ref()
            .zip(descendant)
            .zip(ancestor)
            .and_then(|((clone, descendant), ancestor)| clone.contains(descendant, ancestor).ok())
    }

    fn shift(&self, moves: &[(&BranchName, &Option<CommitId>, &Option<CommitId>)]) -> Option<bool> {
        let moves: Vec<BranchMove> = moves
            .iter()
            .filter_map(|(branch, from, to)| {
                to.as_ref().map(|to| BranchMove {
                    branch: (*branch).clone(),
                    from: (*from).clone(),
                    to: to.clone(),
                })
            })
            .collect();
        self.clone
            .as_ref()
            .map(|clone| clone.move_branches(&moves).is_ok())
    }

    fn update(&self) -> Option<Result<WorkingCopyUpdate, GitError>> {
        self.clone.as_ref().map(SiteRepository::update_working_copy)
    }

    fn problems(&self) -> Option<Vec<IntegrityProblem>> {
        self.clone
            .as_ref()
            .and_then(|clone| clone.verify(&self.names.environments).ok())
            .map(|report| report.problems)
    }

    fn edit(&self, path: &str, content: &[u8]) -> bool {
        self.fixture.edit(&self.destination, path, content).is_ok()
    }

    fn read(
        &self,
        commit: Option<&CommitId>,
        text: &str,
        limit: u64,
    ) -> Option<Result<Vec<u8>, TreeReadError>> {
        self.clone
            .as_ref()
            .zip(commit)
            .zip(path(text))
            .map(|((clone, commit), path)| clone.read(commit, &path, limit))
    }

    fn list(
        &self,
        commit: Option<&CommitId>,
        text: &str,
    ) -> Option<Result<Vec<TreeEntry>, TreeReadError>> {
        self.clone
            .as_ref()
            .zip(commit)
            .zip(path(text))
            .map(|((clone, commit), path)| clone.list(commit, &path))
    }
}

/// An entry named `name` of `kind`.
fn entry(name: &str, kind: EntryKind) -> TreeEntry {
    TreeEntry {
        name: name.to_owned(),
        kind,
    }
}

/// Checks fetching, ancestry, moving branches, the working copy, verification, and reads on a
/// clone of the fixture's source (contracts/library-api.md, `SiteRepository`).
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_repository(fixture: &impl RepositoryFixture, names: &Names) -> Result<(), String> {
    let (main, staging) = (&names.main, &names.staging);
    let c1 = fixture
        .commit(
            main,
            &[("site.toml", b"title = 1\n"), ("content/a.md", b"a\n")],
        )
        .ok();
    let mut session = Session {
        fixture,
        names,
        source: fixture.source(),
        destination: fixture.destination("repository"),
        credentials: FakeCredentials::default(),
        clone: None,
    };
    session.clone = fixture
        .repositories()
        .clone_from(&session.source, &session.destination, &session.credentials)
        .ok();
    let c2 = fixture.commit(main, &[("content/b.md", b"b\n")]).ok();
    let s1 = fixture.commit(staging, &[("content/s.md", b"s\n")]).ok();
    let fetched = session.fetch(&[main.clone(), staging.clone(), names.absent.clone()])
        == Some(vec![
            (main.clone(), c2.clone()),
            (staging.clone(), s1.clone()),
            (names.absent.clone(), None),
        ]);
    let fetch_moves_nothing = session.head(main) == c1 && session.head(staging).is_none();
    let ancestry = session.contains(c2.as_ref(), c1.as_ref()) == Some(true)
        && session.contains(c1.as_ref(), c2.as_ref()) == Some(false)
        && session.contains(c1.as_ref(), c1.as_ref()) == Some(true);
    let moved = session.shift(&[(main, &c1, &c2), (staging, &None, &s1)]) == Some(true)
        && session.head(main) == c2
        && session.head(staging) == s1;
    let s2 = fixture.commit(staging, &[("content/s.md", b"s2\n")]).ok();
    let c3 = fixture.commit(main, &[("content/c.md", b"c\n")]).ok();
    let _ = session.fetch(&[main.clone(), staging.clone()]);
    let stale = session.shift(&[(staging, &s1, &s2), (main, &c1, &c3)]) == Some(false)
        && session.head(staging) == s1
        && session.head(main) == c2;
    let working_copy = working_copy_checks(&session, [&c1, &c2, &c3]);
    let reads = read_checks(&session, c1.as_ref(), c2.as_ref());
    let rewritten = fixture.rewrite(main).ok();
    let rewrite_seen = session.fetch(std::slice::from_ref(main))
        == Some(vec![(main.clone(), rewritten.clone())])
        && session.contains(rewritten.as_ref(), c3.as_ref()) == Some(false)
        && session.head(main) == c3;
    verdict(
        "SiteRepository",
        [
            (
                fetched,
                "fetch must return each branch's remote commit, and none for a branch the remote \
                 lacks",
            ),
            (fetch_moves_nothing, "fetch must not move local branches"),
            (
                ancestry,
                "contains must hold for a commit and its ancestors only",
            ),
            (
                moved,
                "move_branches must create and move every branch given",
            ),
            (
                stale,
                "move_branches must move nothing when any branch is not where it was expected",
            ),
            working_copy[0],
            working_copy[1],
            working_copy[2],
            working_copy[3],
            working_copy[4],
            working_copy[5],
            reads[0],
            reads[1],
            (
                rewrite_seen,
                "a rewritten remote branch must be fetched without moving the local branch",
            ),
        ],
    )
}

/// The working-copy checks: `main` is at `c2` and the working copy at `c1`; `c3` is fetched.
fn working_copy_checks<F: RepositoryFixture>(
    session: &Session<'_, F>,
    [c1, c2, c3]: [&Option<CommitId>; 3],
) -> [(bool, &'static str); 6] {
    let main = &session.names.main;
    let updated = matches!(
        session.update(),
        Some(Ok(WorkingCopyUpdate::Updated { from, to })) if &from == c1 && Some(&to) == c2.as_ref()
    );
    let sound = session.problems() == Some(Vec::new());
    let changed = session.edit("content/a.md", b"edited\n")
        && session.problems()
            == Some(vec![IntegrityProblem::ChangedFile {
                path: "content/a.md".to_owned(),
            }]);
    let nothing_to_do = matches!(session.update(), Some(Ok(WorkingCopyUpdate::Unchanged)));
    let _ = session.shift(&[(main, c2, c3)]);
    let protected = matches!(
        session.update(),
        Some(Err(GitError::WorkingCopyChanged { paths })) if paths == ["content/a.md"]
    );
    let restored = session.edit("content/a.md", b"a\n")
        && matches!(
            session.update(),
            Some(Ok(WorkingCopyUpdate::Updated { from, to })) if &from == c2 && Some(&to) == c3.as_ref()
        )
        && session.problems() == Some(Vec::new());
    [
        (
            updated,
            "update_working_copy must move the working copy to the checked-out branch",
        ),
        (sound, "verify must report a sound clone as sound"),
        (changed, "verify must report a changed tracked file"),
        (
            nothing_to_do,
            "update_working_copy must change nothing when the branch has not moved",
        ),
        (
            protected,
            "update_working_copy must refuse to overwrite changed files, naming them",
        ),
        (
            restored,
            "update_working_copy must proceed once the files are restored",
        ),
    ]
}

/// The read and list checks, on `c1` (without `content/b.md`) and `c2`.
fn read_checks<F: RepositoryFixture>(
    session: &Session<'_, F>,
    c1: Option<&CommitId>,
    c2: Option<&CommitId>,
) -> [(bool, &'static str); 2] {
    let reads = session.read(c2, "site.toml", 1024) == Some(Ok(b"title = 1\n".to_vec()))
        && session.read(c1, "content/b.md", 1024) == Some(Err(TreeReadError::NotFound))
        && session.read(c2, "content", 1024)
            == Some(Err(TreeReadError::NotAFile(EntryKind::Directory)))
        && session.read(c2, "site.toml", 3) == Some(Err(TreeReadError::TooLarge { size: 10 }));
    let lists = session.list(c2, "")
        == Some(Ok(vec![
            entry("content", EntryKind::Directory),
            entry("site.toml", EntryKind::File),
        ]))
        && session.list(c2, "content")
            == Some(Ok(vec![
                entry("a.md", EntryKind::File),
                entry("b.md", EntryKind::File),
            ]))
        && session.list(c2, "site.toml")
            == Some(Err(TreeReadError::NotADirectory(EntryKind::File)))
        && session.list(c2, "content/none") == Some(Err(TreeReadError::NotFound));
    [
        (
            reads,
            "read must return a file's bytes and refuse missing paths, directories, and files \
             over the limit",
        ),
        (
            lists,
            "list must return a directory's entries by name and refuse files and missing paths",
        ),
    ]
}
