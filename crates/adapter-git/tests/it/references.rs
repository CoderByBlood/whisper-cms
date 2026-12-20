//! Changing references after a process was killed while it did
//! (specs/007-git-repository-access/contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use crate::support;

use std::fs::{self, File};
use std::path::PathBuf;

use adapter_git::GixRepository;
use application::repository::{BranchMove, GitError, SiteRepositories, SiteRepository};
use domain::configuration::BranchName;
use domain::repository::CommitId;
use support::GitFixture;
use testkit::conformance::repository::RepositoryFixture;
use testkit::fakes::FakeCredentials;

const MAIN: &str = "refs/heads/main";
const TRACKING: &str = "refs/remotes/origin/main";

fn main_branch() -> BranchName {
    BranchName::new("main").unwrap()
}

/// A clone whose remote has one commit more.
struct Clone {
    fixture: GitFixture,
    repository: GixRepository,
    git: PathBuf,
    first: CommitId,
    second: CommitId,
}

impl Clone {
    fn new() -> Self {
        let fixture = GitFixture::default();
        let first = fixture.commit(&main_branch(), &[("a", b"a")]).unwrap();
        let path = fixture.destination("clone");
        let credentials = FakeCredentials::default();
        let cloned =
            fixture
                .repositories
                .clone_from(&fixture.source(), &path, &first, &credentials);
        let second = fixture.commit(&main_branch(), &[("b", b"b")]).unwrap();
        Self {
            repository: cloned.unwrap(),
            git: path.join(".git"),
            fixture,
            first,
            second,
        }
    }

    /// Makes the lock file of `name`.
    fn lock(&self, name: &str) -> PathBuf {
        let path = self.git.join(format!("{name}.lock"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        path
    }

    /// Writes `text` as the record `number`, as of a process that is not there any more.
    fn record(&self, number: usize, text: &str) -> PathBuf {
        let folder = self.git.join("whisper/references");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(number.to_string());
        fs::write(&path, text).unwrap();
        path
    }

    /// Fetches the second commit and moves the branch to it.
    fn pull(&self) -> Result<(), GitError> {
        let branches = [main_branch()];
        let credentials = FakeCredentials::default();
        let source = self.fixture.source();
        self.repository.fetch(&source, &branches, &credentials)?;
        self.repository.move_branches(&[BranchMove {
            branch: main_branch(),
            from: Some(self.first.clone()),
            to: self.second.clone(),
        }])
    }

    fn assert_pulled(&self) {
        assert_eq!(
            self.repository.head(&main_branch()),
            Ok(Some(self.second.clone()))
        );
    }
}

#[test]
fn what_a_killed_process_left_is_removed() {
    let clone = Clone::new();
    let git = &clone.fixture.git;
    let top = clone.git.parent().unwrap();
    git.run(top, &["pack-refs", "--all"]).unwrap();
    let locks = [MAIN, TRACKING, "packed-refs"].map(|name| clone.lock(name));
    clone.record(0, &format!("{TRACKING}\npacked-refs\n"));
    clone.record(1, &format!("{MAIN}\npacked-refs\n"));
    clone.pull().unwrap();
    clone.assert_pulled();
    assert!(!locks.iter().any(|lock| lock.exists()));
}

#[test]
fn a_lock_of_another_program_is_respected() {
    for record in [None, Some(""), Some("refs/heads/other\n"), Some(MAIN)] {
        let clone = Clone::new();
        let lock = clone.lock(MAIN);
        if let Some(text) = record {
            clone.record(0, text);
        }
        let pulled = clone.pull();
        assert!(matches!(pulled, Err(GitError::Io { .. })), "{pulled:?}");
        assert!(lock.exists(), "{record:?}");
        // The failed pull does not claim the lock either.
        assert!(clone.pull().is_err());
        assert!(lock.exists(), "{record:?}");
        fs::remove_file(&lock).unwrap();
        clone.pull().unwrap();
        clone.assert_pulled();
    }
}

#[test]
fn nothing_is_removed_while_another_process_changes_references() {
    let clone = Clone::new();
    let lock = clone.lock(MAIN);
    clone.record(0, &format!("{MAIN}\n"));
    let other = File::open(clone.record(1, "")).unwrap();
    other.lock().unwrap();
    assert!(clone.pull().is_err());
    assert!(lock.exists());
    drop(other);
    clone.pull().unwrap();
    clone.assert_pulled();
}

#[test]
fn changes_leave_one_empty_record() {
    let clone = Clone::new();
    clone.pull().unwrap();
    let folder = clone.git.join("whisper/references");
    let files = fs::read_dir(folder).unwrap();
    let mut files: Vec<_> = files
        .map(|file| {
            let file = file.unwrap();
            (file.file_name(), file.metadata().unwrap().len())
        })
        .collect();
    files.sort();
    assert_eq!(files, [("0".into(), 0), ("lock".into(), 0)]);
}

#[test]
fn what_cannot_be_removed_or_recorded_is_an_error() {
    let clone = Clone::new();
    let lock = clone.git.join(format!("{MAIN}.lock"));
    fs::create_dir(&lock).unwrap();
    clone.record(0, &format!("{MAIN}\n"));
    assert!(matches!(clone.pull(), Err(GitError::Io { .. })));
    fs::remove_dir(&lock).unwrap();
    let folder = clone.git.join("whisper/references");
    fs::remove_dir_all(&folder).unwrap();
    fs::write(&folder, "in the way").unwrap();
    assert!(matches!(clone.pull(), Err(GitError::Io { .. })));
}
