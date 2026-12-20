//! The conformance suite of the `PackagePlace` port.

use std::collections::BTreeMap;

use application::extensions::{CheckError, PackagePlace, PlaceError};
use domain::extension::PackagePath;
use domain::repository::RepositoryPath;

use super::verdict;

/// The files of a package by their paths.
pub type Files = BTreeMap<String, Vec<u8>>;

/// Checks that placing at `at`, where nothing is, gives exactly the files; that a placed package
/// gives way only when told, and then wholly; and that an error of a file leaves everything as it
/// was. `read` gives the files at a place, if anything is there. `first` and `second` are two
/// different packages.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    working_copy: &impl PackagePlace,
    at: &RepositoryPath,
    (first, second): (&Files, &Files),
    read: impl Fn(&RepositoryPath) -> Option<Files>,
) -> Result<(), String> {
    let place = |files: &Files, error: Option<CheckError>, replace| {
        let files = files.iter().filter_map(|(path, bytes)| {
            let path = PackagePath::new(path).ok();
            path.map(|path| Ok((path, bytes.clone())))
        });
        working_copy.place(at, files.chain(error.map(Err)), replace)
    };
    let broken = || place(second, Some(CheckError::NotFound), true);
    let source = Err(PlaceError::Source(CheckError::NotFound));
    let nothing = broken() == source && read(at).is_none();
    let placed = place(first, None, false) == Ok(()) && read(at).as_ref() == Some(first);
    let occupied =
        place(second, None, false) == Err(PlaceError::Occupied) && read(at).as_ref() == Some(first);
    let kept = broken() == source && read(at).as_ref() == Some(first);
    let replaced = place(second, None, true) == Ok(()) && read(at).as_ref() == Some(second);
    let finished = working_copy.unfinished() == Ok(None) && working_copy.recover() == Ok(false);
    verdict(
        "PackagePlace",
        [
            (
                nothing,
                "an error of a file must be given and leave nothing where nothing was",
            ),
            (placed, "placing must write exactly the files"),
            (
                occupied,
                "what is there must stay, and be reported as occupied, unless it is to be replaced",
            ),
            (
                kept,
                "an error of a file must leave the package that was to be replaced as it was",
            ),
            (replaced, "replacing must leave exactly the new files"),
            (finished, "a finished install must leave nothing to recover"),
        ],
    )
}
