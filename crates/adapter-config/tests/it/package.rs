//! Package folders against the suites of `PackageFiles` and `PackageSeal`, and what only a real
//! folder has (specs/020-extension-packages/contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};

use adapter_config::PackageFolder;
use application::configuration::{ReadError, WriteErrorKind};
use application::content::{ContentEntry, EntryKind};
use application::extensions::{PackageFiles, PackageSeal};
use domain::extension::{Digest, FileList, PackagePath};
use testkit::conformance::content_files::Tree;
use testkit::conformance::{package_files, package_seal};
use testkit::packages::Package;

fn entry(path: &str, kind: EntryKind) -> ContentEntry {
    ContentEntry {
        path: PathBuf::from(path),
        kind,
    }
}

#[test]
fn the_package_folder_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("package");
    let package = Package::theme("acme/plain", "1.0.0");
    package.write(&root).unwrap();
    fs::create_dir_all(root.join("assets/empty/inner")).unwrap();
    fs::write(scratch.path().join("file"), "not a folder").unwrap();
    let mut entries: Vec<ContentEntry> = package
        .files()
        .keys()
        .map(|path| entry(path, EntryKind::File))
        .collect();
    let linked = scratch.path().join("linked");
    let linked_root = super::content::link(&root, &linked);
    if linked_root.is_some() {
        super::content::link(&root.join("module.wasm"), &root.join("assets/link"));
        entries.push(entry("assets/link", EntryKind::Link));
    }
    let tree = Tree {
        root: &root,
        entries,
        files: package
            .files()
            .iter()
            .map(|(path, bytes)| (PathBuf::from(path), bytes.clone()))
            .collect(),
        missing: &scratch.path().join("missing"),
        linked_root,
        file_root: &scratch.path().join("file"),
    };
    // assets, assets/css, assets/empty, assets/empty/inner, templates
    package_files::check(&PackageFolder, &tree, 5).unwrap();
}

#[test]
fn the_walk_stops_at_either_number() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    for index in 0..5 {
        fs::write(root.join(format!("f{index}")), "").unwrap();
        fs::create_dir(root.join(format!("d{index}"))).unwrap();
    }
    let complete = |most| PackageFolder.entries(root, most).map(|e| e.complete);
    assert_eq!(complete(5), Ok(true));
    assert_eq!(complete(4), Ok(false));
    fs::create_dir(root.join("d1/inner")).unwrap();
    assert_eq!(complete(5), Ok(false), "a sixth folder");
    let found = PackageFolder.entries(root, 0).map(|e| e.found);
    assert_eq!(found, Ok(Vec::new()));
}

#[test]
fn what_is_no_file_is_not_read() {
    let scratch = tempfile::tempdir().unwrap();
    assert!(matches!(
        PackageFolder.read(scratch.path(), 9),
        Err(ReadError::Unreadable { .. })
    ));
    // Opening a pipe that nobody writes to would wait for ever.
    #[cfg(unix)]
    {
        let pipe = scratch.path().join("pipe");
        std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap();
        assert!(matches!(
            PackageFolder.read(&pipe, 9),
            Err(ReadError::Unreadable { .. })
        ));
    }
}

/// A list of one file.
fn list() -> FileList {
    FileList::new(vec![(
        PackagePath::new("module.wasm").unwrap(),
        Digest::of(b"x"),
    )])
    .unwrap()
}

#[test]
fn sealing_conforms_and_touches_nothing_else() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path();
    Package::plugin("acme/a", "1.0.0")
        .with("files.sha256", b"old")
        .with("files.sha256.sig", b"old")
        .write(folder)
        .unwrap();
    let read = |path: &str| fs::read(folder.join(path)).ok();
    let others = || (read("extension.toml"), read("module.wasm"));
    let before = others();
    package_seal::check(&PackageFolder, folder, &list(), read).unwrap();
    assert_eq!(others(), before);
    assert_eq!(fs::read_dir(folder).unwrap().count(), 3);
}

/// Sealing a folder in which `blocked` is a folder, so that it can be neither removed nor written.
fn seal_blocked(blocked: &str) -> (bool, PathBuf) {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path();
    fs::write(folder.join("files.sha256.sig"), "old").unwrap();
    let path = folder.join(blocked);
    let _ = fs::remove_file(&path);
    fs::create_dir(&path).unwrap();
    fs::write(path.join("inner"), "").unwrap();
    let sealed = PackageFolder.seal(folder, &list());
    let error = sealed.unwrap_err();
    assert!(matches!(error.kind, WriteErrorKind::Io { .. }));
    let signed = folder.join("files.sha256.sig").exists();
    let path = error.path.strip_prefix(folder).unwrap().to_path_buf();
    (signed, path)
}

#[test]
fn a_list_that_cannot_be_written_has_no_signature_beside_it() {
    let (signed, path) = seal_blocked("files.sha256");
    assert_eq!((signed, path.as_path()), (false, Path::new("files.sha256")));
    let (_, path) = seal_blocked("files.sha256.sig");
    assert_eq!(path, Path::new("files.sha256.sig"));
}
