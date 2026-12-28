//! The repository conformance suites against the fakes, and the fakes' own behaviour that the
//! use-case tests rely on.

use std::path::{Path, PathBuf};

use application::repository::{
    BranchMove, GitError, RemoteCredentials, SiteRepositories, SiteRepository, TreeReadError,
    WorkingFiles,
};
use domain::configuration::{BranchName, RemoteAddress, RepositorySource};
use domain::repository::{
    CommitId, EntryKind, IntegrityProblem, ObjectKind, RepositoryPath, UncommittedChange,
    VerifiedRecord, WorkingCopyUpdate,
};
use testkit::conformance::repository::{
    Names, RepositoryFixture, TreeChange, check_history, check_line, check_repositories,
    check_repository, check_uncommitted,
};
use testkit::fakes::{FakeCommit, FakeCredentials, FakeRepositories};

/// The suites' fixture over the fakes.
pub struct Fake {
    pub repositories: FakeRepositories,
    source: RepositorySource,
}

impl Fake {
    pub fn new() -> Self {
        Self {
            repositories: FakeRepositories::default(),
            source: RepositorySource::Local(PathBuf::from("/source")),
        }
    }
}

impl RepositoryFixture for Fake {
    type Repositories = FakeRepositories;

    fn repositories(&self) -> &FakeRepositories {
        &self.repositories
    }

    fn source(&self) -> RepositorySource {
        self.source.clone()
    }

    fn commit(&self, branch: &BranchName, files: &[(&str, &[u8])]) -> Result<CommitId, String> {
        Ok(self.repositories.remote(&self.source).commit(branch, files))
    }

    fn change(
        &self,
        branch: &BranchName,
        seconds: i64,
        changes: &[(&str, TreeChange<'_>)],
    ) -> Result<CommitId, String> {
        let commit = FakeCommit::default().at(seconds);
        let commit = changes
            .iter()
            .fold(commit, |commit, (path, change)| match change {
                TreeChange::File(content) => commit.entry(path, EntryKind::File, content),
                TreeChange::Executable(content) => {
                    commit.entry(path, EntryKind::ExecutableFile, content)
                }
                TreeChange::Link(target) => commit.entry(path, EntryKind::Link, target.as_bytes()),
                TreeChange::Removed => commit.without(path),
            });
        Ok(self.repositories.remote(&self.source).push(branch, commit))
    }

    fn rewrite(&self, branch: &BranchName) -> Result<CommitId, String> {
        Ok(self.repositories.remote(&self.source).rewrite(branch))
    }

    fn merge(&self, branch: &BranchName, other: &BranchName) -> Result<CommitId, String> {
        let remote = self.repositories.remote(&self.source);
        // The suite merges only `staging`, whose one change is this file.
        let commit = FakeCommit::default().file("content/s.md", "s\n");
        remote
            .head(other)
            .map(|other| remote.push(branch, commit.merging(&other)))
            .ok_or_else(|| format!("there is no branch {other}"))
    }

    fn destination(&self, name: &str) -> PathBuf {
        PathBuf::from("/sites").join(name)
    }

    fn occupy(&self, name: &str) -> Result<PathBuf, String> {
        let path = self.destination(name);
        self.repositories.occupy(&path);
        Ok(path)
    }

    fn edit(&self, clone: &Path, path: &str, content: &[u8]) -> Result<(), String> {
        self.repositories
            .repository(clone)
            .edit(path, Some(content));
        Ok(())
    }
}

#[test]
fn the_fakes_pass_the_conformance_suites() {
    let names = Names::new().unwrap();
    assert_eq!(check_repositories(&Fake::new(), &names), Ok(()));
    assert_eq!(check_repository(&Fake::new(), &names), Ok(()));
    assert_eq!(check_history(&Fake::new(), &names), Ok(()));
    assert_eq!(check_uncommitted(&Fake::new(), &names), Ok(()));
    assert_eq!(check_line(&Fake::new(), &names), Ok(()));
}

/// A fixture whose source never existed and whose edits fail, so the suites report failures.
struct Broken(Fake);

impl RepositoryFixture for Broken {
    type Repositories = FakeRepositories;

    fn repositories(&self) -> &FakeRepositories {
        &self.0.repositories
    }

    fn source(&self) -> RepositorySource {
        RepositorySource::Local(PathBuf::from("/nowhere"))
    }

    fn commit(&self, _: &BranchName, _: &[(&str, &[u8])]) -> Result<CommitId, String> {
        Err("cannot commit".to_owned())
    }

    fn change(
        &self,
        _: &BranchName,
        _: i64,
        _: &[(&str, TreeChange<'_>)],
    ) -> Result<CommitId, String> {
        Err("cannot change".to_owned())
    }

    fn rewrite(&self, _: &BranchName) -> Result<CommitId, String> {
        Err("cannot rewrite".to_owned())
    }

    fn merge(&self, _: &BranchName, _: &BranchName) -> Result<CommitId, String> {
        Err("cannot merge".to_owned())
    }

    fn destination(&self, name: &str) -> PathBuf {
        self.0.destination(name)
    }

    fn occupy(&self, _: &str) -> Result<PathBuf, String> {
        Err("cannot occupy".to_owned())
    }

    fn edit(&self, _: &Path, _: &str, _: &[u8]) -> Result<(), String> {
        Err("cannot edit".to_owned())
    }
}

#[test]
fn the_suites_name_every_rule_that_fails() {
    let names = Names::new().unwrap();
    let repositories = check_repositories(&Broken(Fake::new()), &names).unwrap_err();
    assert!(repositories.contains("SiteRepositories contract does not hold"));
    assert!(repositories.contains("not empty"));
    let repository = check_repository(&Broken(Fake::new()), &names).unwrap_err();
    assert!(repository.contains("SiteRepository contract does not hold"));
    assert!(repository.contains("verify must report a sound clone"));
    let history = check_history(&Broken(Fake::new()), &names).unwrap_err();
    assert!(history.contains("first_parents must follow first parents"));
    assert!(history.contains("the verified record must be empty at first"));
    let uncommitted = check_uncommitted(&Broken(Fake::new()), &names).unwrap_err();
    assert!(uncommitted.contains("must report nothing for a fresh clone"));
    let line = check_line(&Broken(Fake::new()), &names).unwrap_err();
    assert!(line.contains("line must give"));
    assert!(line.contains("read_blob must"));
    assert!(uncommitted.contains("only what is under the folders or files given"));
}

#[test]
fn a_handle_without_a_clone_reports_no_repository() {
    let fake = Fake::new();
    let missing = fake.repositories.repository(Path::new("/nothing"));
    let names = Names::new().unwrap();
    let no_repository = |error: GitError| matches!(error, GitError::NoRepository { .. });
    assert!(no_repository(missing.head(&names.main).unwrap_err()));
    assert!(no_repository(missing.checked_out().unwrap_err()));
    let _ = fake.repositories.remote(&fake.source);
    assert!(no_repository(
        missing
            .fetch(&fake.source, &[], &FakeCredentials::default())
            .unwrap_err()
    ));
    assert!(no_repository(missing.move_branches(&[]).unwrap_err()));
    assert!(no_repository(missing.update_working_copy().unwrap_err()));
    assert!(no_repository(missing.unfinished_update().unwrap_err()));
    assert!(no_repository(missing.uncommitted(&[]).unwrap_err()));
    assert!(no_repository(
        missing
            .verify(&names.environments, None, WorkingFiles::Read)
            .unwrap_err()
    ));
    missing.edit("a", Some(b"a"));
    missing.lose(&CommitId::from_bytes([1; 20]));
    missing.interrupt_next_update();
    missing.detach();
    assert!(missing.working_copy().is_empty());
}

#[test]
fn scripted_failures_happen_once_and_calls_are_logged() {
    let fake = Fake::new();
    let main = BranchName::new("main").unwrap();
    let commit = fake
        .repositories
        .remote(&fake.source)
        .commit(&main, &[("a", b"a")]);
    let clone = fake
        .repositories
        .clone_from(
            &fake.source,
            Path::new("/c"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    let broken = || GitError::Damaged {
        reason: "broken".to_owned(),
    };
    for operation in ["open", "list", "read"] {
        fake.repositories.fail(operation, broken());
    }
    assert_eq!(
        fake.repositories.open(Path::new("/c")).err(),
        Some(broken())
    );
    assert!(fake.repositories.open(Path::new("/c")).unwrap().is_some());
    assert_eq!(
        clone.list(&commit, &RepositoryPath::root()),
        Err(TreeReadError::Git(broken()))
    );
    assert_eq!(
        clone.read(&commit, &RepositoryPath::new("a").unwrap(), 10),
        Err(TreeReadError::Git(broken()))
    );
    assert_eq!(
        clone.read(&commit, &RepositoryPath::new("a").unwrap(), 10),
        Ok(b"a".to_vec())
    );
    assert_eq!(
        fake.repositories.calls(),
        ["clone", "open", "open", "list", "read", "read"]
    );
    fake.repositories.fail_after(1, broken());
    assert_eq!(clone.head(&main), Ok(Some(commit)));
    assert_eq!(clone.head(&main), Err(broken()));
    assert!(clone.head(&main).is_ok());
}

#[test]
fn remotes_check_reachability_and_tokens() {
    let fake = Fake::new();
    let address =
        RepositorySource::Remote(RemoteAddress::parse("https://git.example/site.git").unwrap());
    let remote = fake.repositories.remote(&address);
    let main = BranchName::new("main").unwrap();
    let commit = remote.commit(&main, &[("a", b"a")]);
    remote.require_token("right");
    let clone = |credentials: &FakeCredentials, name: &str| {
        fake.repositories
            .clone_from(&address, Path::new(name), &commit, credentials)
            .map(|_| ())
    };
    assert_eq!(
        clone(&FakeCredentials::default(), "/a"),
        Err(GitError::CredentialsRefused {
            address: "https://git.example/site.git".to_owned(),
            token_stored: false
        })
    );
    let wrong = FakeCredentials::with_token("wrong");
    assert!(matches!(
        clone(&wrong, "/b"),
        Err(GitError::CredentialsRefused {
            token_stored: true,
            ..
        })
    ));
    assert_eq!(wrong.asked(), 1);
    let failing = FakeCredentials::failing(GitError::NoSource);
    assert_eq!(clone(&failing, "/c"), Err(GitError::NoSource));
    let right = FakeCredentials::with_token("right");
    assert_eq!(clone(&right, "/d"), Ok(()));
    let clone_there = fake.repositories.open(Path::new("/d")).unwrap().unwrap();
    let fetch = || clone_there.fetch(&address, std::slice::from_ref(&main), &right);
    remote.set_slow(true);
    assert!(matches!(fetch(), Err(GitError::TooSlow { .. })));
    remote.set_slow(false);
    assert_eq!(fetch(), Ok(vec![(main.clone(), Some(commit.clone()))]));
    remote.set_unreachable(true);
    assert!(matches!(
        clone(&FakeCredentials::with_token("right"), "/e"),
        Err(GitError::Unreachable { .. })
    ));
    assert_eq!(
        FakeCredentials::with_token("").token().map(|t| t.is_none()),
        Ok(true)
    );
}

#[test]
fn an_empty_remote_has_no_commit_to_trust() {
    let fake = Fake::new();
    let _ = fake.repositories.remote(&fake.source);
    let start = CommitId::from_bytes([1; 20]);
    let result = fake.repositories.clone_from(
        &fake.source,
        Path::new("/empty"),
        &start,
        &FakeCredentials::default(),
    );
    assert_eq!(
        result.map(|_| ()),
        Err(GitError::TrustedCommitMissing { commit: start })
    );
    assert!(
        fake.repositories
            .open(Path::new("/empty"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_fake_simulates_damage_and_interrupted_updates() {
    let fake = Fake::new();
    let names = Names::new().unwrap();
    let remote = fake.repositories.remote(&fake.source);
    let c1 = remote.commit(&names.main, &[("a", b"a"), ("b", b"b")]);
    let clone = fake
        .repositories
        .clone_from(
            &fake.source,
            Path::new("/c"),
            &c1,
            &FakeCredentials::default(),
        )
        .unwrap();
    clone
        .record_verified(&VerifiedRecord::default().with(names.main.clone(), c1.clone()))
        .unwrap();
    let handle = fake.repositories.repository(Path::new("/c"));
    let problems = || {
        clone
            .verify(&names.environments, None, WorkingFiles::Read)
            .unwrap()
            .problems
    };
    let production = names.environments.iter().next().unwrap().0.clone();
    let staging = names.environments.iter().nth(1).unwrap().0.clone();
    let missing_branch = IntegrityProblem::MissingBranch {
        environment: staging,
        branch: names.staging.clone(),
    };
    assert_eq!(problems(), std::slice::from_ref(&missing_branch));
    handle.edit("a", None);
    assert_eq!(
        clone.uncommitted(&[RepositoryPath::new("a").unwrap()]),
        Ok(vec![UncommittedChange::Missing {
            path: "a".to_owned()
        }])
    );
    assert_eq!(
        problems(),
        [
            missing_branch.clone(),
            IntegrityProblem::MissingFile {
                path: "a".to_owned()
            }
        ]
    );
    handle.edit("a", Some(b"a"));
    let c2 = remote.commit(&names.main, &[("a", b"a2"), ("b", b"b2")]);
    let _ = clone
        .fetch(
            &fake.source,
            std::slice::from_ref(&names.main),
            &FakeCredentials::default(),
        )
        .unwrap();
    clone
        .move_branches(&[BranchMove {
            branch: names.main.clone(),
            from: Some(c1.clone()),
            to: c2.clone(),
        }])
        .unwrap();
    clone
        .record_verified(&VerifiedRecord::default().with(names.main.clone(), c2.clone()))
        .unwrap();
    handle.lose(&c1);
    assert_eq!(
        problems(),
        [
            IntegrityProblem::MissingObject {
                environment: production,
                object: c1.object().clone(),
                kind: ObjectKind::Commit,
            },
            missing_branch
        ]
    );
    handle.interrupt_next_update();
    assert!(matches!(
        clone.update_working_copy(),
        Err(GitError::Io { .. })
    ));
    assert!(problems().contains(&IntegrityProblem::UnfinishedUpdate { target: c2.clone() }));
    assert_eq!(clone.unfinished_update(), Ok(Some(c2.clone())));
    assert_eq!(
        clone.update_working_copy(),
        Ok(WorkingCopyUpdate::Finished { to: c2 })
    );
    assert_eq!(clone.unfinished_update(), Ok(None));
    assert_eq!(
        handle.working_copy().get("b").map(Vec::as_slice),
        Some(b"b2".as_slice())
    );
}
