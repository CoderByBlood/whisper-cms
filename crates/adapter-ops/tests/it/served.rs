//! What only a file has, for the commit that was served last. What both notes share is in `file.rs`
//! (specs/040-blue-green-swaps research R13; constitution IV.1).

use std::fs;

use adapter_ops::{FileServed, FileTold};
use application::live::ToldStore as _;
use application::note::NoteError;
use application::serving::ServedStore as _;
use testkit::conformance::served_store::{first, second};
use testkit::conformance::told_store;

#[test]
fn the_file_says_what_it_is() {
    let folder = tempfile::tempdir().unwrap();
    FileServed::new(folder.path()).write(&first()).unwrap();
    let served = first();
    let expected = format!(
        "# WhisperCMS writes this: the commit that this server served last.\n\
         schema = 1\nenvironment = \"{}\"\ncommit = \"{}\"\n",
        served.environment, served.commit
    );
    let file = folder.path().join("served.toml");
    assert_eq!(fs::read_to_string(file).unwrap(), expected);
}

#[test]
fn a_file_that_is_not_what_was_written_is_told_apart_and_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let store = FileServed::new(folder.path());
    store.write(&first()).unwrap();
    let file = folder.path().join("served.toml");
    let good = fs::read_to_string(&file).unwrap();
    let served = first();
    for text in [
        String::new(),
        good[..good.len() / 2].to_owned(),
        good.replace(served.environment.as_str(), "Not a name"),
        good.replace(served.commit.as_str(), "main"),
    ] {
        fs::write(&file, &text).unwrap();
        let read = store.read();
        assert!(matches!(read, Err(NoteError::Damaged { .. })), "{text}");
    }
    fs::write(&file, "schema = 2\n").unwrap();
    assert_eq!(store.read(), Err(NoteError::Newer { found: 2, known: 1 }));
    store.write(&second()).unwrap();
    assert_eq!(store.read(), Ok(Some(second())));
}

/// Neither note is lost when the other is written, or when both are restored from a copy.
#[test]
fn both_notes_are_beside_each_other() {
    let folder = tempfile::tempdir().unwrap();
    let (served, told) = (FileServed::new(folder.path()), FileTold::new(folder.path()));
    served.write(&first()).unwrap();
    told.write(&told_store::second()).unwrap();
    let restored = tempfile::tempdir().unwrap();
    for file in ["served.toml", "told.toml"] {
        fs::copy(folder.path().join(file), restored.path().join(file)).unwrap();
    }
    served.write(&second()).unwrap();
    let read = FileServed::new(restored.path()).read();
    assert_eq!(read, Ok(Some(first())));
    let read = FileTold::new(restored.path()).read();
    assert_eq!(read, Ok(Some(told_store::second())));
}
