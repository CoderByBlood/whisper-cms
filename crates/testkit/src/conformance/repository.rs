//! The conformance suites of the `SiteRepositories` and `SiteRepository` ports
//! (specs/007-git-repository-access/contracts/library-api.md and
//! specs/008-commit-signer-verification/contracts/library-api.md).
//!
//! The suites drive an implementation through a [`RepositoryFixture`], which builds history on a
//! source repository and edits a clone's working copy the way that implementation can: in memory
//! for the fake, with Git itself for the adapter.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::repository::{
    Beginning, BranchMove, ChangedPath, CommitRecord, GitError, SiteRepositories, SiteRepository,
    TreeReadError, WorkingFiles,
};
use domain::configuration::{
    BranchName, EnvironmentName, Environments, InvalidValue, RepositorySource,
};
use domain::repository::{
    CheckedOut, CommitId, EntryKind, FileChange, IntegrityProblem, ObjectId, RepositoryPath,
    TreeEntry, UncommittedChange, VerifiedRecord, WorkingCopyUpdate,
};

use super::verdict;
use crate::fakes::FakeCredentials;

/// One change of a commit's files.
#[derive(Clone, Copy, Debug)]
pub enum TreeChange<'a> {
    /// The path is added or replaced by a file with these bytes.
    File(&'a [u8]),
    /// The same, with the executable bit.
    Executable(&'a [u8]),
    /// The path is added or replaced by a symbolic link.
    Link(&'a str),
    /// The path is removed.
    Removed,
}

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

    /// Commits `changes` on the source's `branch`, as [`RepositoryFixture::commit`] does,
    /// `seconds` after the start of 1970, and returns the commit.
    ///
    /// # Errors
    ///
    /// A message when the commit cannot be made.
    fn change(
        &self,
        branch: &BranchName,
        seconds: i64,
        changes: &[(&str, TreeChange<'_>)],
    ) -> Result<CommitId, String>;

    /// Replaces the last commit of the source's `branch` with a new one, rewriting its history,
    /// and returns the new commit.
    ///
    /// # Errors
    ///
    /// A message when the history cannot be rewritten.
    fn rewrite(&self, branch: &BranchName) -> Result<CommitId, String>;

    /// Merges the source's `other` into its `branch`, whose commit stays the first parent, and
    /// returns the merge commit.
    ///
    /// # Errors
    ///
    /// A message when the merge cannot be made.
    fn merge(&self, branch: &BranchName, other: &BranchName) -> Result<CommitId, String>;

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
/// not empty is refused; a clone checks out the source's default branch at the commit to start
/// from and can be opened afterwards; a source that cannot be reached, or whose default branch
/// lacks that commit, is reported and leaves nothing behind.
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
    let _ = fixture.commit(&names.main, &[("site.toml", b"title = 2\n")]);
    let elsewhere = fixture
        .commit(&names.staging, &[("site.toml", b"title = 3\n")])
        .unwrap_or_else(|_| CommitId::from_bytes([1; 20]));
    let start = first
        .clone()
        .unwrap_or_else(|| CommitId::from_bytes([2; 20]));
    let destination = fixture.destination("clone");
    let nothing_before = matches!(repositories.open(&destination), Ok(None));
    let occupied = fixture.occupy("occupied").ok();
    let refused = occupied.as_ref().is_some_and(|path| {
        matches!(
            repositories.clone_from(&source, path, &start, &credentials),
            Err(GitError::DestinationNotEmpty { path: refused }) if &refused == path
        )
    });
    let missing = RepositorySource::Local(fixture.destination("no-such-source"));
    let unreachable_destination = fixture.destination("from-nowhere");
    let unreachable = matches!(
        repositories.clone_from(&missing, &unreachable_destination, &start, &credentials),
        Err(GitError::Unreachable { .. })
    ) && matches!(repositories.open(&unreachable_destination), Ok(None));
    let untrusted = matches!(
        repositories.clone_from(&source, &destination, &elsewhere, &credentials),
        Err(GitError::TrustedCommitMissing { commit }) if commit == elsewhere
    ) && matches!(repositories.open(&destination), Ok(None));
    let clone = repositories
        .clone_from(&source, &destination, &start, &credentials)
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
                untrusted,
                "cloning from a commit the source's default branch lacks must fail naming it and \
                 leave nothing behind",
            ),
            (
                checked_out,
                "a clone must check out the source's default branch at the commit to start from",
            ),
            (
                head,
                "a clone must have the default branch at the commit to start from",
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
    /// Clones the source from `commit`.
    fn start(&mut self, commit: Option<&CommitId>) {
        self.clone = commit.and_then(|commit| {
            self.fixture
                .repositories()
                .clone_from(&self.source, &self.destination, commit, &self.credentials)
                .ok()
        });
    }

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

    fn remote_heads(&self, branches: &[BranchName]) -> Option<Vec<(BranchName, Option<CommitId>)>> {
        let clone = self.clone.as_ref();
        clone.and_then(|clone| {
            { clone.remote_heads(&self.source, branches, &self.credentials) }.ok()
        })
    }

    /// Whether the clone is unfinished, as it is and opened again.
    fn unfinished(&self) -> [bool; 2] {
        let opened = self.fixture.repositories().open(&self.destination);
        let opened = opened.ok().flatten();
        [self.clone.as_ref(), opened.as_ref()]
            .map(|one| one.is_some_and(SiteRepository::unfinished))
    }

    /// Finishes the clone, twice, as nobody has to know whether it is.
    fn finish(&self) -> bool {
        let clone = self.clone.as_ref();
        clone.is_some_and(|clone| clone.finish().is_ok() && clone.finish().is_ok())
    }

    fn holds(&self, commit: Option<&CommitId>) -> Option<bool> {
        let clone = self.clone.as_ref().zip(commit);
        clone.and_then(|(clone, commit)| clone.holds(commit).ok())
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
        self.problems_trusting(None)
    }

    fn problems_trusting(&self, trusted: Option<&CommitId>) -> Option<Vec<IntegrityProblem>> {
        self.problems_of(trusted, WorkingFiles::Read)
    }

    fn problems_of(
        &self,
        trusted: Option<&CommitId>,
        files: WorkingFiles,
    ) -> Option<Vec<IntegrityProblem>> {
        self.clone
            .as_ref()
            .and_then(|clone| clone.verify(&self.names.environments, trusted, files).ok())
            .map(|report| report.problems)
    }

    /// Records `heads` as the verified commits.
    fn record(&self, heads: &[(&BranchName, &Option<CommitId>)]) -> Option<VerifiedRecord> {
        let record = heads
            .iter()
            .filter_map(|(branch, commit)| commit.as_ref().map(|commit| (*branch, commit)))
            .fold(VerifiedRecord::default(), |record, (branch, commit)| {
                record.with(branch.clone(), commit.clone())
            });
        self.clone
            .as_ref()
            .and_then(|clone| clone.record_verified(&record).ok())
            .map(|()| record)
    }

    fn uncommitted(&self, under: &[&str]) -> Option<Vec<UncommittedChange>> {
        let under: Option<Vec<RepositoryPath>> = under.iter().map(|text| path(text)).collect();
        self.clone
            .as_ref()
            .zip(under)
            .and_then(|(clone, under)| clone.uncommitted(&under).ok())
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

    fn beginning(
        &self,
        commit: Option<&CommitId>,
        text: &str,
        most: usize,
    ) -> Option<Result<Beginning, TreeReadError>> {
        { self.clone.as_ref().zip(commit).zip(path(text)) }
            .map(|((clone, commit), path)| clone.beginning(commit, &path, most))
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
    session.start(c1.as_ref());
    let c2 = fixture.commit(main, &[("content/b.md", b"b\n")]).ok();
    let s1 = fixture.commit(staging, &[("content/s.md", b"s\n")]).ok();
    let new = session.unfinished() == [true, true];
    let three = [main.clone(), staging.clone(), names.absent.clone()];
    let heads = Some(vec![
        (main.clone(), c2.clone()),
        (staging.clone(), s1.clone()),
        (names.absent.clone(), None),
    ]);
    let asked = session.remote_heads(&three) == heads
        && session.holds(c2.as_ref()) == Some(false)
        && session.holds(s1.as_ref()) == Some(false);
    let fetched = session.fetch(&three) == heads && session.holds(c2.as_ref()) == Some(true);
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
                new && session.finish() && session.unfinished() == [false, false],
                "a clone must be unfinished, also when it is opened again, until it is finished",
            ),
            (
                asked,
                "asking for the remote's commits must return what a fetch does, and get none of them",
            ),
            (
                fetched,
                "fetch must get and return each branch's remote commit, and none for a branch the remote \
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
            working_copy[6],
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
) -> [(bool, &'static str); 7] {
    let main = &session.names.main;
    let staging = &session.names.staging;
    let unverified = session.problems_trusting(c1.as_ref()).is_some_and(|all| {
        let heads = [(main, c2.clone()), (staging, session.head(staging))];
        heads.iter().all(|(branch, commit)| {
            commit.as_ref().is_some_and(|head| {
                all.iter().any(|problem| {
                    matches!(problem, IntegrityProblem::UnverifiedBranch { branch: at, commit, .. }
                            if at == *branch && commit == head)
                })
            })
        })
    });
    // `c2` is in the history of `c3`, so recording `c3` covers both.
    let _ = session.record(&[(main, c3), (staging, &session.head(staging))]);
    let updated = matches!(
        session.update(),
        Some(Ok(WorkingCopyUpdate::Updated { from, to })) if &from == c1 && Some(&to) == c2.as_ref()
    );
    let sound = session.problems() == Some(Vec::new());
    let edited = Some(vec![IntegrityProblem::ChangedFile {
        path: "content/a.md".to_owned(),
    }]);
    let changed = session.edit("content/a.md", b"edited\n")
        && [WorkingFiles::Read, WorkingFiles::AsRecorded]
            .into_iter()
            .all(|files| session.problems_of(None, files) == edited);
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
            unverified,
            "verify must report each branch at a commit that was not verified",
        ),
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
) -> [(bool, &'static str); 3] {
    let reads = session.read(c2, "site.toml", 1024) == Some(Ok(b"title = 1\n".to_vec()))
        && session.read(c1, "content/b.md", 1024) == Some(Err(TreeReadError::NotFound))
        && session.read(c2, "content", 1024)
            == Some(Err(TreeReadError::NotAFile(EntryKind::Directory)))
        && session.read(c2, "site.toml", 3) == Some(Err(TreeReadError::TooLarge { size: 10 }));
    let file = b"title = 1\n";
    let begins = [0, 1, file.len(), file.len() + 1].iter().all(|most| {
        let whole = Beginning::of(file.to_vec(), *most);
        session.beginning(c2, "site.toml", *most) == Some(Ok(whole))
    }) && session.beginning(c1, "content/b.md", 1)
        == Some(Err(TreeReadError::NotFound))
        && session.beginning(c2, "content", 1)
            == Some(Err(TreeReadError::NotAFile(EntryKind::Directory)));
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
            begins,
            "beginning must give the first bytes of a file and its whole size, and refuse missing paths \
             and directories",
        ),
        (
            lists,
            "list must return a directory's entries by name and refuse files and missing paths",
        ),
    ]
}

/// Checks what signature verification reads and records, on a clone of the fixture's source: the
/// commits a history adds, with their parents; the first-parent line; the paths a commit
/// changes; which commits are present; and the record of verified commits.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_history(fixture: &impl RepositoryFixture, names: &Names) -> Result<(), String> {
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
        destination: fixture.destination("history"),
        credentials: FakeCredentials::default(),
        clone: None,
    };
    session.start(c1.as_ref());
    let c2 = fixture.commit(main, &[("content/b.md", b"b\n")]).ok();
    let s1 = fixture.commit(staging, &[("content/s.md", b"s\n")]).ok();
    let c3 = fixture.commit(main, &[("site.toml", b"title = 2\n")]).ok();
    let merge = fixture.merge(main, staging).ok();
    let _ = session.fetch(&[main.clone(), staging.clone()]);
    let all = [c1, c2, s1, c3, merge]
        .into_iter()
        .collect::<Option<Vec<_>>>();
    let checks = session
        .clone
        .as_ref()
        .zip(all.as_deref().and_then(|all| all.as_array()))
        .map_or([false; 5], history_checks);
    let recorded = record_checks(&session, c1_of(all.as_deref()), main, staging);
    verdict(
        "SiteRepository",
        [
            (
                checks[0],
                "commits must give each commit of a history that no hidden commit has, with its \
                 parents",
            ),
            (
                checks[1],
                "commits must give no signature for an unsigned commit, and its content",
            ),
            (
                checks[2],
                "first_parents must follow first parents to the commit given, or to the root",
            ),
            (
                checks[3],
                "changed_paths must give the files changed since the first parent, or every file",
            ),
            (checks[4], "holds must hold only for commits present"),
            (
                recorded,
                "the verified record must be empty at first, then as last recorded, also when \
                 opened again",
            ),
        ],
    )
}

/// The first of `commits`.
fn c1_of(commits: Option<&[CommitId]>) -> Option<&CommitId> {
    commits.and_then(<[CommitId]>::first)
}

/// The checks of [`check_history`] on the history `c1`, `c2`, then `s1` beside `c3`, then their
/// merge.
fn history_checks<R: SiteRepository>(
    (clone, [c1, c2, s1, c3, merge]): (&R, &[CommitId; 5]),
) -> [bool; 5] {
    let added = |hidden: &[&CommitId], tip: &CommitId| {
        let hidden: Vec<CommitId> = hidden.iter().map(|commit| (*commit).clone()).collect();
        clone.commits(&hidden, tip).map(|mut commits| {
            commits.sort_by(|a, b| a.id.cmp(&b.id));
            commits
        })
    };
    let ids = |commits: Result<Vec<CommitRecord>, GitError>| {
        commits.map(|commits| {
            commits
                .into_iter()
                .map(|commit| (commit.id, commit.parents))
                .collect::<Vec<_>>()
        })
    };
    let expected = |commits: &[(&CommitId, &[&CommitId])]| {
        let mut expected: Vec<(CommitId, Vec<CommitId>)> = commits
            .iter()
            .map(|(id, parents)| {
                (
                    (*id).clone(),
                    parents.iter().map(|parent| (*parent).clone()).collect(),
                )
            })
            .collect();
        expected.sort();
        Ok(expected)
    };
    let walk = ids(added(&[c3], merge)) == expected(&[(merge, &[c3, s1]), (s1, &[c2])])
        && ids(added(&[], c2)) == expected(&[(c2, &[c1]), (c1, &[])])
        && ids(added(&[c3, s1], s1)) == expected(&[])
        && ids(added(&[merge], c1)) == expected(&[]);
    let unsigned = added(&[c1], c2).is_ok_and(|commits| {
        commits
            .iter()
            .all(|commit| commit.signature.is_none() && !commit.payload.is_empty())
    });
    let line = |until: &CommitId| clone.first_parents(merge, until).ok();
    let copies = |commits: &[&CommitId]| {
        Some(
            commits
                .iter()
                .map(|commit| (*commit).clone())
                .collect::<Vec<_>>(),
        )
    };
    let lines = line(merge) == copies(&[merge])
        && line(c2) == copies(&[merge, c3, c2])
        && line(s1) == copies(&[merge, c3, c2, c1]);
    let changed = |commit: &CommitId| {
        clone.changed_paths(commit).ok().map(|mut paths| {
            paths.sort_by_key(|path| format!("{path:?}"));
            paths
        })
    };
    let files = |names: &[&str]| {
        names
            .iter()
            .map(|name| path(name).map(ChangedPath::Valid))
            .collect::<Option<Vec<_>>>()
    };
    let differences = changed(c1) == files(&["content/a.md", "site.toml"])
        && changed(c2) == files(&["content/b.md"])
        && changed(c3) == files(&["site.toml"])
        && changed(merge) == files(&["content/s.md"]);
    let present = clone.holds(merge) == Ok(true)
        && clone.holds(c1) == Ok(true)
        && clone.holds(&CommitId::from_bytes([7; 20])) == Ok(false);
    [walk, unsigned, lines, differences, present]
}

/// Whether the verified record of the clone of `session` reads back as recorded.
fn record_checks<F: RepositoryFixture>(
    session: &Session<'_, F>,
    commit: Option<&CommitId>,
    main: &BranchName,
    staging: &BranchName,
) -> bool {
    let commit = commit.cloned();
    let read = || {
        session
            .clone
            .as_ref()
            .and_then(|clone| clone.verified().ok())
    };
    let empty = read() == Some(VerifiedRecord::default());
    let both = session.record(&[(main, &commit), (staging, &commit)]);
    let kept = both.is_some() && read() == both;
    let one = session.record(&[(main, &commit)]);
    let replaced = one.is_some() && read() == one;
    let reopened = session
        .fixture
        .repositories()
        .open(&session.destination)
        .ok()
        .flatten()
        .and_then(|clone| clone.verified().ok());
    empty && kept && replaced && reopened == one
}

/// Checks `line`, `changed_files`, and `read_blob` on a clone of the fixture's source whose
/// history has a merge, files added, changed, removed, made executable, and replaced by a link,
/// and folders that did not change (specs/015-redirects/contracts/library-api.md).
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_line(fixture: &impl RepositoryFixture, names: &Names) -> Result<(), String> {
    let (main, staging) = (&names.main, &names.staging);
    let change = |branch: &BranchName, seconds: i64, changes: &[(&str, TreeChange<'_>)]| {
        fixture.change(branch, seconds, changes).ok()
    };
    let c1 = change(
        main,
        1_000,
        &[
            ("site.toml", TreeChange::File(b"title = 1\n")),
            ("content/a.md", TreeChange::File(b"a\n")),
            ("content/b.md", TreeChange::File(b"b\n")),
            ("content/deep/er/c.md", TreeChange::File(b"c\n")),
            ("content/link.md", TreeChange::Link("a.md")),
            ("contents.md", TreeChange::File(b"beside\n")),
            ("taxonomies/t.toml", TreeChange::File(b"t\n")),
        ],
    );
    let mut session = Session {
        fixture,
        names,
        source: fixture.source(),
        destination: fixture.destination("line"),
        credentials: FakeCredentials::default(),
        clone: None,
    };
    session.start(c1.as_ref());
    // Committed at an earlier time than its parent, which only its committer chose.
    let c2 = change(
        main,
        500,
        &[
            ("site.toml", TreeChange::File(b"title = 2\n")),
            ("content/a.md", TreeChange::File(b"a changed\n")),
            ("content/b.md", TreeChange::Executable(b"b\n")),
            ("content/deep/er/c.md", TreeChange::Removed),
            ("content/deep/er/d.md", TreeChange::File(b"c\n")),
            ("contents.md", TreeChange::File(b"still beside\n")),
        ],
    );
    let s1 = change(
        staging,
        2_000,
        &[("content/s.md", TreeChange::File(b"s\n"))],
    );
    let c3 = change(main, 3_000, &[("content/b.md", TreeChange::Link("a.md"))]);
    let merge = fixture.merge(main, staging).ok();
    let _ = session.fetch(&[main.clone(), staging.clone()]);
    let all = [c1, c2, s1, c3, merge]
        .into_iter()
        .collect::<Option<Vec<_>>>();
    let checks = session
        .clone
        .as_ref()
        .zip(all.as_deref().and_then(|all| all.as_array()))
        .map_or([false; 7], line_checks);
    verdict(
        "SiteRepository",
        [
            (
                checks[0],
                "line must give the first parents of a commit, oldest first, with their \
                 committer times, from a known one on",
            ),
            (
                checks[1],
                "changed_files must give each file whose bytes differ, sorted by path, and no \
                 other",
            ),
            (
                checks[2],
                "changed_files must give every file when there is no earlier commit",
            ),
            (
                checks[3],
                "changed_files must count links as absent and ignore a change of mode alone",
            ),
            (
                checks[4],
                "read_blob must give a file's bytes, and refuse one larger than the limit",
            ),
            (
                checks[5],
                "line, changed_files, objects, and read_blob must report a missing object as damage",
            ),
            (
                checks[6],
                "objects must give the same id for what is equal and another for what is not, and none for \
                 what is absent",
            ),
        ],
    )
}

/// The checks of [`check_line`] on the history `c1`, `c2`, then `s1` beside `c3`, then their
/// merge.
fn line_checks<R: SiteRepository>(
    (clone, [c1, c2, s1, c3, merge]): (&R, &[CommitId; 5]),
) -> [bool; 7] {
    let since = |tip: &CommitId, known: Option<&CommitId>| {
        clone.line(tip, known).map_or_default(|line| {
            line.into_iter()
                .map(|commit| (commit.id, commit.time.as_second()))
                .collect::<Vec<_>>()
        })
    };
    let times = |tip: &CommitId| since(tip, None);
    let known = since(merge, Some(c2)) == times(merge).get(1..).unwrap_or_default()
        && since(merge, Some(merge)) == times(merge).get(3..).unwrap_or_default()
        && since(merge, Some(s1)) == times(merge);
    let mut merged = times(merge);
    let last = merged.pop().map(|(id, _)| id);
    let line = merged == [(c1.clone(), 1_000), (c2.clone(), 500), (c3.clone(), 3_000)]
        && last.as_ref() == Some(merge)
        && times(s1) == [(c1.clone(), 1_000), (c2.clone(), 500), (s1.clone(), 2_000)]
        && times(c1) == [(c1.clone(), 1_000)]
        && known;
    // Each change as its path, whether the file was there, and whether it is.
    let changed = |commit: &CommitId, before: Option<&CommitId>, under: &[&str]| {
        let under: Vec<RepositoryPath> = under.iter().filter_map(|text| path(text)).collect();
        clone.changed_files(commit, before, &under).ok()
    };
    let shape = |changes: Option<Vec<FileChange>>| {
        changes.unwrap_or_default().into_iter().fold(
            String::new(),
            |text, FileChange { path, was, is }| {
                format!(
                    "{text}{path}:{}{} ",
                    u8::from(was.is_some()),
                    u8::from(is.is_some())
                )
            },
        )
    };
    let folders = ["content", "site.toml", "taxonomies"];
    let differing = shape(changed(c2, Some(c1), &folders))
        == "content/a.md:11 content/deep/er/c.md:10 content/deep/er/d.md:01 site.toml:11 "
        && shape(changed(c2, Some(c1), &["content/deep"]))
            == "content/deep/er/c.md:10 content/deep/er/d.md:01 "
        && shape(changed(merge, Some(c3), &folders)) == "content/s.md:01 "
        && shape(changed(c2, Some(c2), &folders)).is_empty()
        && shape(changed(c2, Some(c1), &["taxonomies", "absent"])).is_empty()
        && shape(changed(c2, Some(c1), &[""])).ends_with("contents.md:11 site.toml:11 ");
    let every = shape(changed(c1, None, &folders))
        == "content/a.md:01 content/b.md:01 content/deep/er/c.md:01 site.toml:01 \
            taxonomies/t.toml:01 ";
    let links = shape(changed(c3, Some(c2), &folders)) == "content/b.md:10 "
        && shape(changed(c2, Some(c3), &folders)) == "content/b.md:01 ";
    let blobs = changed(c2, Some(c1), &["content"]).map_or_default(|changes| {
        changes
            .into_iter()
            .flat_map(|change| [change.was, change.is])
            .collect::<Vec<_>>()
    });
    let read = |at: usize, limit: u64| {
        blobs
            .get(at)
            .and_then(Option::as_ref)
            .map(|blob| clone.read_blob(blob, limit))
    };
    let bytes = read(0, 2) == Some(Ok(b"a\n".to_vec()))
        && read(1, 100) == Some(Ok(b"a changed\n".to_vec()))
        && read(1, 9) == Some(Err(TreeReadError::TooLarge { size: 10 }))
        // Equal bytes have equal ids, whatever their path.
        && blobs.get(2).is_some_and(Option::is_some)
        && blobs.get(2) == blobs.get(5);
    let gone = CommitId::from_bytes([7; 20]);
    let damage = matches!(clone.line(&gone, None), Err(GitError::Damaged { .. }))
        && matches!(
            clone.read_blob(&domain::repository::BlobId::from_bytes([7; 20]), 100),
            Err(TreeReadError::Git(GitError::Damaged { .. }))
        )
        && [(&gone, None), (&gone, Some(c1)), (c1, Some(&gone))]
            .into_iter()
            .all(|(commit, before)| {
                matches!(
                    clone.changed_files(commit, before, &[]),
                    Err(GitError::Damaged { .. })
                )
            });
    let damage = damage
        && matches!(
            clone.objects(&gone, &paths(&["content"])),
            Err(GitError::Damaged { .. })
        );
    [
        line,
        differing,
        every,
        links,
        bytes,
        damage,
        identifies(clone, [c1, c2, c3]),
    ]
}

/// The paths that `texts` write.
fn paths(texts: &[&str]) -> Vec<RepositoryPath> {
    texts.iter().filter_map(|text| path(text)).collect()
}

/// Whether the ids of files and folders are the same in two commits just when these have the same there.
fn identifies(clone: &impl SiteRepository, [c1, c2, c3]: [&CommitId; 3]) -> bool {
    let asked = [
        "taxonomies",
        "content",
        "site.toml",
        "content/deep",
        "policy",
        "content/a.md",
    ];
    let ids = |commit: &CommitId| {
        let ids = clone.objects(commit, &paths(&asked));
        ids.unwrap_or_default()
    };
    let (first, second, third) = (ids(c1), ids(c2), ids(c3));
    let same = |one: &[Option<ObjectId>], other: &[Option<ObjectId>]| {
        let both = one.iter().zip(other);
        both.map(|(one, other)| one == other).collect::<Vec<_>>()
    };
    let there = |ids: &[Option<ObjectId>]| ids.iter().map(Option::is_some).collect::<Vec<_>>();
    let known = [true, true, true, true, false, true];
    [&first, &second, &third]
        .iter()
        .all(|ids| there(ids) == known)
        && same(&first, &second) == [true, false, false, false, true, false]
        && same(&second, &third) == [true, false, true, true, true, true]
}

/// Checks `uncommitted` on a clone of the fixture's source: a fresh clone has no changes; edited
/// tracked files are changed and new files are added, sorted by path; only paths under those
/// asked for are reported, whether a folder or a file is asked for; names starting with `.` are
/// ignored; and a fresh clone has no unfinished update
/// (specs/010-content-index/contracts/library-api.md).
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_uncommitted(fixture: &impl RepositoryFixture, names: &Names) -> Result<(), String> {
    let c1 = fixture
        .commit(
            &names.main,
            &[
                ("site.toml", b"title = 1\n"),
                ("content/a.md", b"a\n"),
                ("content/sub/b.md", b"b\n"),
                ("other/x.md", b"x\n"),
            ],
        )
        .ok();
    let mut session = Session {
        fixture,
        names,
        source: fixture.source(),
        destination: fixture.destination("uncommitted"),
        credentials: FakeCredentials::default(),
        clone: None,
    };
    session.start(c1.as_ref());
    let watched = ["site.toml", "content"];
    let clean = session.uncommitted(&watched) == Some(Vec::new())
        && session
            .clone
            .as_ref()
            .is_some_and(|clone| clone.unfinished_update() == Ok(None));
    let edited = [
        "content/a.md",
        "content/new.md",
        "content/.hidden",
        "other/x.md",
        "site.toml",
    ]
    .iter()
    .all(|path| session.edit(path, b"edited\n"));
    let change = |kind: fn(String) -> UncommittedChange, path: &str| kind(path.to_owned());
    let changed = |path: String| UncommittedChange::Changed { path };
    let added = |path: String| UncommittedChange::Added { path };
    let reported = edited
        && session.uncommitted(&watched)
            == Some(vec![
                change(changed, "content/a.md"),
                change(added, "content/new.md"),
                change(changed, "site.toml"),
            ]);
    let narrowed = session.uncommitted(&["content/sub"]) == Some(Vec::new())
        && session.uncommitted(&["content/a.md"]) == Some(vec![change(changed, "content/a.md")]);
    verdict(
        "SiteRepository",
        [
            (
                clean,
                "uncommitted and unfinished_update must report nothing for a fresh clone",
            ),
            (
                reported,
                "uncommitted must report changed and added files under the paths given, sorted, ignoring names that start with `.`",
            ),
            (
                narrowed,
                "uncommitted must report only what is under the folders or files given",
            ),
        ],
    )
}
