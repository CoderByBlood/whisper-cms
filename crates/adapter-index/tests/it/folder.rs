//! The folder of the index as `tantivy` sees it, beside processes that have its files open
//! (specs/030-site-search research R15).

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use adapter_index::{IndexFolder, SiteIndex};
use application::index::{INDEX_SCHEMA_VERSION, IndexStore};
use tantivy::Directory;
use tantivy::directory::error::OpenReadError;
use tantivy::directory::{TerminatingWrite, WatchCallback};

use crate::files::{build, built};

#[test]
fn files_are_written_read_replaced_and_removed() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = IndexFolder::open(scratch.path()).unwrap();
    let (list, data) = (Path::new("list"), Path::new("data"));
    assert!(matches!(
        folder.atomic_read(list),
        Err(OpenReadError::FileDoesNotExist(_))
    ));
    for text in ["one", "two"] {
        folder.atomic_write(list, text.as_bytes()).unwrap();
        assert_eq!(folder.atomic_read(list).unwrap(), text.as_bytes());
    }
    let mut writing = folder.open_write(data).unwrap();
    writing.write_all(b"bytes").unwrap();
    writing.terminate().unwrap();
    folder.sync_directory().unwrap();
    assert!(folder.exists(data).unwrap());
    let read = folder.open_read(data).unwrap().read_bytes().unwrap();
    assert_eq!(read.as_slice(), b"bytes");
    drop(read);
    folder.delete(data).unwrap();
    assert!(!folder.exists(data).unwrap());
    drop(folder.watch(WatchCallback::new(|| ())).unwrap());
    assert!(IndexFolder::open(&scratch.path().join("none")).is_err());
}

#[test]
fn what_stays_denied_or_is_no_file_is_an_error() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = IndexFolder::open(scratch.path()).unwrap();
    // A folder is no file on any system: reading it is an error, and on Windows it is denied.
    let within = Path::new("within");
    fs::create_dir(scratch.path().join(within)).unwrap();
    let error = folder.atomic_read(within).unwrap_err();
    assert!(matches!(error, OpenReadError::IoError { .. }), "{error}");
    denied(scratch.path(), &folder);
}

/// Replacing a file in a folder that nothing may be written to.
#[cfg(unix)]
fn denied(path: &Path, folder: &IndexFolder) {
    use std::os::unix::fs::PermissionsExt;
    let allow = |mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    assert!(allow(0o500).is_ok());
    let written = folder.atomic_write(Path::new("list"), b"one");
    assert!(allow(0o700).is_ok());
    assert_eq!(
        written.map_err(|error| error.kind()),
        Err(ErrorKind::PermissionDenied)
    );
}

/// Replacing a file with the name of a folder.
#[cfg(windows)]
fn denied(_: &Path, folder: &IndexFolder) {
    let written = folder.atomic_write(Path::new("within"), b"one");
    assert_eq!(
        written.map_err(|error| error.kind()),
        Err(ErrorKind::PermissionDenied)
    );
}

/// Each file that a rebuild replaces is held open by a reader for a while. Only Windows minds.
#[test]
fn a_rebuild_waits_for_who_has_a_file_open() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let site = build(INDEX_SCHEMA_VERSION);
    built(&index, &site).unwrap();
    let names = [".managed.json", "meta.json"];
    let held = names.map(|name| File::open(scratch.path().join(name)).unwrap());
    let reader = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    built(&index, &site).unwrap();
    reader.join().unwrap();
    assert!(index.open().is_ok());
}
