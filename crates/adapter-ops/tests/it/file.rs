//! What only a file has: it can be damaged, half written, of another version, read by others, and copied
//! (specs/039-live-content-updates research R14; constitution IV.1).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::PathBuf;

use adapter_ops::FileTold;
use application::live::{Told, ToldStore as _};
use application::note::NoteError;
use tempfile::TempDir;
use testkit::conformance::told_store::{first, second};

struct Folder(TempDir);

impl Folder {
    /// With a note of the first state.
    fn new() -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        folder.store().write(&first()).unwrap();
        folder
    }

    fn store(&self) -> FileTold {
        FileTold::new(self.0.path())
    }

    fn file(&self) -> PathBuf {
        self.0.path().join("told.toml")
    }

    fn unfinished(&self) -> PathBuf {
        self.0.path().join("told.toml.new")
    }
}

#[test]
fn the_file_says_what_it_is_and_has_nothing_of_the_site() {
    let folder = Folder::new();
    let Told {
        environment,
        commit,
        moment,
    } = first();
    let expected = format!(
        "# WhisperCMS writes this: up to where the plugins of this server were told of changed content.\n\
         schema = 1\nenvironment = \"{environment}\"\ncommit = \"{commit}\"\nmoment = \"{moment}\"\n"
    );
    assert_eq!(fs::read_to_string(folder.file()).unwrap(), expected);
}

#[test]
fn a_file_that_is_not_what_was_written_is_told_apart_and_replaced() {
    let folder = Folder::new();
    let good = fs::read_to_string(folder.file()).unwrap();
    let Told {
        environment,
        commit,
        moment,
    } = first();
    let wrong = [
        String::new(),
        good[..good.len() / 2].to_owned(),
        "schema = \"one\"\n".to_owned(),
        good.replace(environment.as_str(), "Not a name"),
        good.replace(commit.as_str(), "main"),
        good.replace(&moment.to_string(), "yesterday"),
    ];
    for text in wrong {
        fs::write(folder.file(), &text).unwrap();
        let read = folder.store().read();
        assert!(matches!(read, Err(NoteError::Damaged { .. })), "{text}");
    }
    fs::write(folder.file(), b"schema = \xff").unwrap();
    let read = folder.store().read();
    assert!(matches!(read, Err(NoteError::Damaged { .. })), "{read:?}");
    folder.store().write(&second()).unwrap();
    assert_eq!(folder.store().read(), Ok(Some(second())));
}

#[test]
fn a_file_of_a_newer_version_is_told_apart() {
    let folder = Folder::new();
    // It can have anything else.
    fs::write(folder.file(), "schema = 2\nservers = []\n").unwrap();
    let newer = NoteError::Newer { found: 2, known: 1 };
    assert_eq!(folder.store().read(), Err(newer));
}

/// What an end of the server or the computer leaves at each step: a part of the new file, or all of it, under its other
/// name.
#[test]
fn an_end_in_the_middle_leaves_the_note_before() {
    for left in ["", "schema = 1\nenviron"] {
        let folder = Folder::new();
        fs::write(folder.unfinished(), left).unwrap();
        assert_eq!(folder.store().read(), Ok(Some(first())));
        folder.store().write(&second()).unwrap();
        assert_eq!(folder.store().read(), Ok(Some(second())));
        assert!(!folder.unfinished().exists());
    }
}

#[test]
fn what_cannot_be_written_leaves_the_note_before() {
    let folder = Folder::new();
    // Nothing can be written there, as on a full disk.
    fs::create_dir(folder.unfinished()).unwrap();
    let written = folder.store().write(&second());
    assert!(matches!(written, Err(NoteError::Unusable { .. })));
    assert_eq!(folder.store().read(), Ok(Some(first())));
}

#[test]
fn what_cannot_be_read_is_no_missing_note() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("told.toml")).unwrap();
    let read = FileTold::new(folder.path()).read();
    assert!(matches!(read, Err(NoteError::Unusable { .. })), "{read:?}");
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_it() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = Folder::new();
    let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(folder.file()), 0o600);
    assert_eq!(mode(folder.0.path().to_owned()), 0o700);
}

/// Constitution IV.1: a backup that was not restored is none.
#[test]
fn a_copy_that_is_put_back_is_the_note_of_then() {
    let folder = Folder::new();
    let backup = tempfile::tempdir().unwrap();
    let copy = backup.path().join("told.toml");
    fs::copy(folder.file(), &copy).unwrap();
    folder.store().write(&second()).unwrap();
    let restored = tempfile::tempdir().unwrap();
    fs::copy(&copy, restored.path().join("told.toml")).unwrap();
    assert_eq!(FileTold::new(restored.path()).read(), Ok(Some(first())));
}
