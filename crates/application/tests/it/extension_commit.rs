//! `CommitPackages`: the packages in one commit, read from its Git tree.

use std::path::{Path, PathBuf};

use application::content::{ContentEntry, EntryKind};
use application::extensions::{CommitPackages, PackageFiles};
use application::repository::SiteRepositories;
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::EntryKind as TreeKind;
use testkit::conformance::content_files::Tree;
use testkit::conformance::package_files::check;
use testkit::fakes::{FakeCredentials, FakeRepositories};

fn entry(path: &str, kind: EntryKind) -> ContentEntry {
    ContentEntry {
        path: PathBuf::from(path),
        kind,
    }
}

#[test]
fn the_packages_of_a_commit_conform_and_the_walk_stops() {
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let commit = repositories.remote(&source).commit_kinds(
        &BranchName::new("main").unwrap(),
        &[
            ("site.toml", TreeKind::File, b"title = 1\n"),
            ("linked", TreeKind::Link, b"extensions"),
            ("extensions/acme/a/module.wasm", TreeKind::File, b"a"),
            ("extensions/acme/a/link", TreeKind::Link, b"module.wasm"),
            ("extensions/acme/b/module.wasm", TreeKind::File, b"b"),
            ("extensions/other", TreeKind::Submodule, b""),
        ],
    );
    let clone = repositories
        .clone_from(
            &source,
            Path::new("/sites/clone"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    let packages = CommitPackages::new(&clone, commit);
    let tree = Tree {
        root: Path::new("extensions"),
        entries: vec![
            entry("acme/a/link", EntryKind::Link),
            entry("acme/a/module.wasm", EntryKind::File),
            entry("acme/b/module.wasm", EntryKind::File),
            entry("other", EntryKind::Other),
        ],
        files: vec![
            (PathBuf::from("acme/a/module.wasm"), b"a".to_vec()),
            (PathBuf::from("acme/b/module.wasm"), b"b".to_vec()),
        ],
        missing: Path::new("nothing"),
        linked_root: Some(Path::new("linked")),
        file_root: Path::new("site.toml"),
    };
    // acme, acme/a, acme/b
    assert_eq!(check(&packages, &tree, 3), Ok(()));
    // Nothing is listed below a folder that is one too many.
    let listed = packages.entries(Path::new("extensions/acme"), 1).unwrap();
    assert!(!listed.complete && listed.found.is_empty());
}
