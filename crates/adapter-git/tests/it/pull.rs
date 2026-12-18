//! Fetching, ancestry, and moving branches with `GixRepositories` (FR-004 to FR-007).

use crate::support;

use std::fs;

use application::repository::{BranchMove, GitError, SiteRepositories, SiteRepository};
use domain::configuration::BranchName;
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
fn fetching_updates_only_the_remote_tracking_references() {
    let fixture = GitFixture::default();
    let first = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    let second = fixture.commit(&branch("main"), &[("b", b"b")]).unwrap();
    let staging = fixture.commit(&branch("staging"), &[("s", b"s")]).unwrap();
    let fetched = clone
        .fetch(
            &fixture.source(),
            &[branch("main"), branch("staging"), branch("absent")],
            &FakeCredentials::default(),
        )
        .unwrap();
    assert_eq!(
        fetched,
        [
            (branch("main"), Some(second.clone())),
            (branch("staging"), Some(staging.clone())),
            (branch("absent"), None),
        ]
    );
    assert_eq!(clone.head(&branch("main")), Ok(Some(first.clone())));
    assert_eq!(clone.head(&branch("staging")), Ok(None));
    assert_eq!(
        fixture
            .git
            .run(&path, &["rev-parse", "refs/remotes/origin/staging"])
            .unwrap(),
        staging.as_str()
    );
    assert_eq!(clone.contains(&second, &first), Ok(true));
    assert_eq!(clone.contains(&first, &second), Ok(false));
    assert!(fs::read(path.join("b")).is_err());
    let unknown = domain::repository::CommitId::from_bytes([7; 20]);
    assert!(matches!(
        clone.contains(&unknown, &first),
        Err(GitError::Damaged { .. })
    ));
}

#[test]
fn branches_move_all_or_none() {
    let fixture = GitFixture::default();
    let first = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    let second = fixture.commit(&branch("main"), &[("b", b"b")]).unwrap();
    let staging = fixture.commit(&branch("staging"), &[("s", b"s")]).unwrap();
    let _ = clone
        .fetch(
            &fixture.source(),
            &[branch("main"), branch("staging")],
            &FakeCredentials::default(),
        )
        .unwrap();
    let stale = [
        BranchMove {
            branch: branch("staging"),
            from: None,
            to: staging.clone(),
        },
        BranchMove {
            branch: branch("main"),
            from: Some(second.clone()),
            to: second.clone(),
        },
    ];
    assert!(matches!(
        clone.move_branches(&stale),
        Err(GitError::Io { .. })
    ));
    assert_eq!(clone.head(&branch("staging")), Ok(None));
    assert_eq!(clone.head(&branch("main")), Ok(Some(first.clone())));
    let accepted = [
        BranchMove {
            branch: branch("staging"),
            from: None,
            to: staging.clone(),
        },
        BranchMove {
            branch: branch("main"),
            from: Some(first),
            to: second.clone(),
        },
    ];
    clone.move_branches(&accepted).unwrap();
    assert_eq!(clone.head(&branch("staging")), Ok(Some(staging)));
    assert_eq!(clone.head(&branch("main")), Ok(Some(second)));
    clone.move_branches(&[]).unwrap();
}

#[test]
fn a_source_that_disappears_is_unreachable() {
    let fixture = GitFixture::default();
    let _ = fixture.commit(&branch("main"), &[("a", b"a")]).unwrap();
    let path = fixture.destination("clone");
    let clone = fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &path,
            &fixture.start(),
            &FakeCredentials::default(),
        )
        .unwrap();
    fs::remove_dir_all(fixture.source_path()).unwrap();
    assert!(matches!(
        clone.fetch(
            &fixture.source(),
            &[branch("main")],
            &FakeCredentials::default()
        ),
        Err(GitError::Unreachable { .. })
    ));
    let reopened = fixture.repositories.open(&path).unwrap().unwrap();
    assert!(reopened.head(&branch("main")).unwrap().is_some());
}
