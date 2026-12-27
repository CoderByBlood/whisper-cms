//! `CommitContent`: the content files of one commit, read from its Git tree.

use std::path::{Path, PathBuf};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use application::index::CommitContent;
use application::repository::{GitError, SiteRepositories};
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::{CommitId, EntryKind as TreeKind};
use testkit::conformance::content_files::{Tree, check};
use testkit::fakes::{FakeCredentials, FakeRepositories, FakeRepository};

/// A clone of a fake source whose one commit holds `files`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn cloned(files: &[(&str, TreeKind, &[u8])]) -> (FakeRepositories, FakeRepository, CommitId) {
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let commit = repositories
        .remote(&source)
        .commit_kinds(&BranchName::new("main").unwrap(), files);
    let clone = repositories
        .clone_from(
            &source,
            Path::new("/sites/clone"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    (repositories, clone, commit)
}

fn entry(path: &str, kind: EntryKind) -> ContentEntry {
    ContentEntry {
        path: PathBuf::from(path),
        kind,
    }
}

const TREE: &[(&str, TreeKind, &[u8])] = &[
    ("site.toml", TreeKind::File, b"title = 1\n"),
    ("content/a.md", TreeKind::File, b"a\n"),
    ("content/empty.md", TreeKind::File, b""),
    ("content/run.sh", TreeKind::ExecutableFile, b"echo\n"),
    ("content/sub/b.md", TreeKind::File, b"b\n"),
    ("content/sub/deeper/c.md", TreeKind::File, b"c\n"),
    ("content/link.md", TreeKind::Link, b"a.md"),
    ("content/module", TreeKind::Submodule, b""),
    ("linked", TreeKind::Link, b"content"),
];

#[test]
fn commit_content_passes_the_content_files_suite() {
    let (_repositories, clone, commit) = cloned(TREE);
    let files = CommitContent::new(&clone, commit);
    let tree = Tree {
        root: Path::new("content"),
        entries: vec![
            entry("a.md", EntryKind::File),
            entry("empty.md", EntryKind::File),
            entry("run.sh", EntryKind::File),
            entry("sub/b.md", EntryKind::File),
            entry("sub/deeper/c.md", EntryKind::File),
            entry("link.md", EntryKind::Link),
            entry("module", EntryKind::Other),
        ],
        files: vec![
            (PathBuf::from("a.md"), b"a\n".to_vec()),
            (PathBuf::from("empty.md"), Vec::new()),
            (PathBuf::from("run.sh"), b"echo\n".to_vec()),
            (PathBuf::from("sub/b.md"), b"b\n".to_vec()),
            (PathBuf::from("sub/deeper/c.md"), b"c\n".to_vec()),
        ],
        missing: Path::new("nothing/here"),
        linked_root: Some(Path::new("linked")),
        file_root: Path::new("site.toml"),
    };
    assert_eq!(check(&files, &tree), Ok(()));
}

#[test]
fn the_whole_tree_is_listed_from_its_top_and_current_folders_are_ignored() {
    let (_repositories, clone, commit) = cloned(&[("content/a.md", TreeKind::File, b"a\n")]);
    let files = CommitContent::new(&clone, commit);
    assert_eq!(
        files.entries(Path::new("")),
        Ok(vec![entry("content/a.md", EntryKind::File)])
    );
    assert_eq!(
        files.read(Path::new("./content/./a.md"), 10),
        Ok(b"a\n".to_vec())
    );
}

#[test]
fn paths_outside_the_tree_are_not_found() {
    let (_repositories, clone, commit) = cloned(TREE);
    let files = CommitContent::new(&clone, commit);
    for path in ["../content", "content/../site.toml", "/content"] {
        assert_eq!(files.entries(Path::new(path)), Err(ReadError::NotFound));
        assert_eq!(files.read(Path::new(path), 100), Err(ReadError::NotFound));
        assert_eq!(
            files.beginning(Path::new(path), 1),
            Err(ReadError::NotFound)
        );
    }
}

#[test]
fn a_submodule_or_folder_cannot_be_read_as_a_file() {
    let (_repositories, clone, commit) = cloned(TREE);
    let files = CommitContent::new(&clone, commit);
    for path in ["content/module", "content/sub"] {
        assert!(matches!(
            files.read(Path::new(path), 100),
            Err(ReadError::Unreadable { .. })
        ));
    }
}

#[test]
fn a_repository_that_cannot_be_read_is_reported_unreadable() {
    let (repositories, clone, commit) = cloned(TREE);
    let files = CommitContent::new(&clone, commit);
    let damaged = || GitError::Damaged {
        reason: "broken".to_owned(),
    };
    repositories.fail("list", damaged());
    assert!(matches!(
        files.entries(Path::new("content")),
        Err(ReadError::Unreadable { .. })
    ));
    repositories.fail("read", damaged());
    assert!(matches!(
        files.read(Path::new("content/a.md"), 100),
        Err(ReadError::Unreadable { .. })
    ));
}

#[test]
fn a_folder_that_cannot_be_listed_is_an_unreadable_entry_and_not_entered() {
    let (repositories, clone, commit) = cloned(TREE);
    let files = CommitContent::new(&clone, commit);
    // The first listing is `content`; the next is the last folder found in it, `sub`.
    repositories.fail_after(
        1,
        GitError::Damaged {
            reason: "broken".to_owned(),
        },
    );
    let listed = files.entries(Path::new("content")).unwrap();
    assert!(
        listed.iter().any(|found| found.path == Path::new("sub")
            && matches!(found.kind, EntryKind::Unreadable(_)))
    );
    assert!(
        !listed
            .iter()
            .any(|found| found.path.starts_with("sub") && found.path != Path::new("sub"))
    );
    assert!(listed.contains(&entry("a.md", EntryKind::File)));
}
