//! The uncommitted changes of a `GixRepository`'s working copy (specs/010-content-index research R5).

#[expect(
    dead_code,
    reason = "these tests make their clones from the newest commit"
)]
mod support;

use std::fs;

use application::repository::{SiteRepositories, SiteRepository};
use domain::configuration::BranchName;
use domain::repository::{RepositoryPath, UncommittedChange};
use support::GitFixture;
use testkit::conformance::repository::{Names, RepositoryFixture, check_uncommitted};
use testkit::fakes::FakeCredentials;

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn paths(texts: &[&str]) -> Vec<RepositoryPath> {
    texts
        .iter()
        .map(|text| RepositoryPath::new(*text).unwrap())
        .collect()
}

/// A clone of a source holding `files` on `main`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn cloned(fixture: &GitFixture, files: &[(&str, &[u8])]) -> adapter_git::GixRepository {
    let commit = fixture
        .commit(&BranchName::new("main").unwrap(), files)
        .unwrap();
    fixture
        .repositories
        .clone_from(
            &fixture.source(),
            &fixture.destination("clone"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap()
}

#[test]
fn a_gix_repository_reports_uncommitted_changes_as_the_port_says() {
    assert_eq!(
        check_uncommitted(&GitFixture::default(), &Names::new().unwrap()),
        Ok(())
    );
}

#[test]
fn an_emptied_working_copy_reports_every_tracked_file_missing() {
    let fixture = GitFixture::default();
    let clone = cloned(
        &fixture,
        &[("site.toml", b"title = 1\n"), ("content/a.md", b"a\n")],
    );
    let root = fixture.destination("clone");
    fs::remove_file(root.join("site.toml")).unwrap();
    fs::remove_dir_all(root.join("content")).unwrap();
    assert_eq!(
        clone.uncommitted(&paths(&["site.toml", "content", "policy"])),
        Ok(vec![
            UncommittedChange::Missing {
                path: "content/a.md".to_owned()
            },
            UncommittedChange::Missing {
                path: "site.toml".to_owned()
            },
        ])
    );
}

#[test]
fn nested_folders_and_files_are_found_and_only_under_the_paths_given() {
    let fixture = GitFixture::default();
    let clone = cloned(
        &fixture,
        &[("content/a/b/c.md", b"c\n"), ("other.md", b"o\n")],
    );
    let root = fixture.destination("clone");
    fs::create_dir_all(root.join("content/a/b/d/e")).unwrap();
    fs::write(root.join("content/a/b/d/e/new.md"), b"new\n").unwrap();
    fs::write(root.join("content/a/b/c.md"), b"changed\n").unwrap();
    fs::create_dir_all(root.join("content/.drafts")).unwrap();
    fs::write(root.join("content/.drafts/x.md"), b"x\n").unwrap();
    fs::write(root.join("other.md"), b"changed\n").unwrap();
    let everything = vec![
        UncommittedChange::Changed {
            path: "content/a/b/c.md".to_owned(),
        },
        UncommittedChange::Added {
            path: "content/a/b/d/e/new.md".to_owned(),
        },
    ];
    assert_eq!(clone.uncommitted(&paths(&["content"])), Ok(everything));
    assert_eq!(
        clone.uncommitted(&paths(&["content/a/b/c.md"])),
        Ok(vec![UncommittedChange::Changed {
            path: "content/a/b/c.md".to_owned(),
        }])
    );
    assert_eq!(
        clone.uncommitted(&paths(&["content/a/b/d/e/new.md"])),
        Ok(vec![UncommittedChange::Added {
            path: "content/a/b/d/e/new.md".to_owned(),
        }])
    );
    assert_eq!(
        clone.uncommitted(&paths(&["content/a/b/c"])),
        Ok(Vec::new())
    );
    assert_eq!(clone.uncommitted(&[]), Ok(Vec::new()));
}

#[test]
fn paths_that_do_not_exist_report_nothing() {
    let fixture = GitFixture::default();
    let clone = cloned(&fixture, &[("content/a.md", b"a\n")]);
    assert_eq!(
        clone.uncommitted(&paths(&["absent/folder"])),
        Ok(Vec::new())
    );
}

#[test]
fn a_damaged_git_index_is_reported() {
    let fixture = GitFixture::default();
    let clone = cloned(&fixture, &[("content/a.md", b"a\n")]);
    fs::write(
        fixture.destination("clone").join(".git").join("index"),
        b"not an index",
    )
    .unwrap();
    assert!(clone.uncommitted(&paths(&["content"])).is_err());
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = GitFixture::default();
    let clone = cloned(&fixture, &[("content/a.md", b"a\n")]);
    let locked = fixture.destination("clone").join("content").join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let result = clone.uncommitted(&paths(&["content"]));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err(), "{result:?}");
}
