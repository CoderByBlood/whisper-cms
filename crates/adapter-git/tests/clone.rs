//! Cloning with `GixRepositories` from fixture repositories over local paths (FR-001 to
//! FR-003, FR-016).

mod support;

use std::fs;
use std::path::PathBuf;

use application::repository::{GitError, SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::CheckedOut;
use support::GitFixture;
use testkit::conformance::repository::RepositoryFixture;
use testkit::fakes::FakeCredentials;

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn branch(name: &str) -> BranchName {
    BranchName::new(name).unwrap()
}

#[test]
fn a_clone_checks_out_the_default_branch_into_a_missing_or_empty_directory() {
    let fixture = GitFixture::default();
    let first = fixture
        .commit(
            &branch("main"),
            &[("site.toml", b"title = 1\n"), ("a/b.md", b"b\n")],
        )
        .unwrap();
    let _ = fixture
        .commit(&branch("staging"), &[("s.md", b"s\n")])
        .unwrap();
    let empty = fixture.destination("empty");
    fs::create_dir(&empty).unwrap();
    for path in [fixture.destination("missing"), empty] {
        let clone = fixture
            .repositories
            .clone_from(&fixture.source(), &path, &FakeCredentials::default())
            .unwrap();
        assert_eq!(
            clone.checked_out(),
            Ok(Some(CheckedOut {
                branch: branch("main"),
                commit: first.clone()
            }))
        );
        assert_eq!(clone.head(&branch("staging")), Ok(None));
        assert_eq!(fs::read(path.join("a/b.md")).unwrap(), b"b\n");
        assert_eq!(
            fixture.git.run(&path, &["status", "--porcelain"]).unwrap(),
            ""
        );
        assert_eq!(
            fixture
                .git
                .run(&path, &["rev-parse", "refs/remotes/origin/main"])
                .unwrap(),
            first.as_str()
        );
        assert_eq!(fixture.git.run(&path, &["remote"]).unwrap(), "");
    }
}

#[test]
fn a_clone_never_replaces_what_is_in_the_destination() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let occupied = fixture.occupy("occupied").unwrap();
    let result =
        fixture
            .repositories
            .clone_from(&fixture.source(), &occupied, &FakeCredentials::default());
    assert!(matches!(result, Err(GitError::DestinationNotEmpty { path }) if path == occupied));
    assert_eq!(fs::read(occupied.join("notes.txt")).unwrap(), b"mine");
}

#[test]
fn a_failed_clone_leaves_nothing_behind() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let nowhere = RepositorySource::Local(fixture.destination("nowhere"));
    let missing = fixture.destination("missing");
    let result = fixture
        .repositories
        .clone_from(&nowhere, &missing, &FakeCredentials::default());
    assert!(matches!(result, Err(GitError::Unreachable { .. })));
    assert!(!missing.exists());
    let empty = fixture.destination("empty");
    fs::create_dir(&empty).unwrap();
    let result = fixture
        .repositories
        .clone_from(&nowhere, &empty, &FakeCredentials::default());
    assert!(matches!(result, Err(GitError::Unreachable { .. })));
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    let file = fixture.destination("file");
    fs::write(&file, "").unwrap();
    let below_a_file = file.join("clone");
    let result = fixture.repositories.clone_from(
        &fixture.source(),
        &below_a_file,
        &FakeCredentials::default(),
    );
    assert!(matches!(result, Err(GitError::Io { .. })));
}

#[test]
fn a_remote_with_no_commits_clones_to_an_empty_repository() {
    let fixture = GitFixture::default();
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(&fixture.source(), &path, &FakeCredentials::default())
        .unwrap();
    assert_eq!(clone.checked_out(), Ok(None));
    assert_eq!(clone.head(&branch("main")), Ok(None));
    assert!(path.join(".git").is_dir());
}

#[test]
fn opening_finds_only_a_repository_with_a_working_copy() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let missing = fixture.destination("missing");
    assert!(matches!(fixture.repositories.open(&missing), Ok(None)));
    let plain = fixture.occupy("plain").unwrap();
    assert!(matches!(fixture.repositories.open(&plain), Ok(None)));
    assert!(matches!(
        fixture.repositories.open(&fixture.source_path()),
        Ok(Some(_))
    ));
    let broken = fixture.destination("broken");
    fs::create_dir_all(broken.join(".git")).unwrap();
    assert!(matches!(
        fixture.repositories.open(&broken),
        Err(GitError::Damaged { .. })
    ));
    let _: PathBuf = broken;
}

#[test]
fn a_remote_head_that_names_no_branch_is_refused() {
    let fixture = GitFixture::default();
    let source = fixture.source_path();
    let _ = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    fixture.git.run(&source, &["tag", "v1"]).unwrap();
    for (name, args) in [
        ("tagged", ["symbolic-ref", "HEAD", "refs/tags/v1"]),
        ("detached", ["checkout", "--quiet", "--detach"]),
    ] {
        if name == "detached" {
            fixture
                .git
                .run(&source, &["symbolic-ref", "HEAD", "refs/heads/main"])
                .unwrap();
        }
        fixture.git.run(&source, &args).unwrap();
        let path = fixture.destination(name);
        let result =
            fixture
                .repositories
                .clone_from(&fixture.source(), &path, &FakeCredentials::default());
        assert!(matches!(result, Err(GitError::Damaged { .. })), "{name}");
        assert!(!path.exists());
    }
}

#[test]
fn a_clone_interrupted_while_writing_files_empties_the_directory_it_was_given() {
    let fixture = GitFixture::with(adapter_git::GixRepositories::default().interrupted(1));
    let _ = fixture
        .commit(&branch("main"), &[("a.md", b"a\n"), ("b.md", b"b\n")])
        .unwrap();
    let empty = fixture.destination("empty");
    fs::create_dir(&empty).unwrap();
    assert!(matches!(
        fixture
            .repositories
            .clone_from(&fixture.source(), &empty, &FakeCredentials::default()),
        Err(GitError::Io { .. })
    ));
    assert!(empty.is_dir());
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
}

#[test]
fn a_remote_head_naming_a_branch_not_yet_made_clones_with_nothing_checked_out() {
    let fixture = GitFixture::default();
    let _ = fixture
        .commit(&branch("main"), &[("a.md", b"a\n")])
        .unwrap();
    fixture
        .git
        .run(
            &fixture.source_path(),
            &["symbolic-ref", "HEAD", "refs/heads/later"],
        )
        .unwrap();
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(&fixture.source(), &path, &FakeCredentials::default())
        .unwrap();
    assert_eq!(clone.checked_out(), Ok(None));
    assert_eq!(clone.head(&branch("main")), Ok(None));
    assert!(!path.join("a.md").exists());
}
