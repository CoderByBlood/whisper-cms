//! The conformance suite of the `PackageSeal` port.

use std::path::Path;

use application::extensions::PackageSeal;
use domain::extension::{FileList, PackagePath};

use super::verdict;

/// Checks that sealing the package at `folder`, which has a signature and perhaps a list already,
/// writes exactly the text of `list` and removes the signature; and that sealing again changes
/// nothing. `read` gives the bytes of a file of the package.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    writer: &impl PackageSeal,
    folder: &Path,
    list: &FileList,
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<(), String> {
    let signed = read(PackagePath::SIGNATURE).is_some();
    let sealed = || {
        writer.seal(folder, list) == Ok(())
            && read(PackagePath::LIST).as_deref() == Some(list.text().as_bytes())
    };
    let first = sealed();
    let removed = signed && read(PackagePath::SIGNATURE).is_none();
    verdict(
        "PackageSeal",
        [
            (first, "sealing must write the text of the list"),
            (removed, "sealing must remove the signature"),
            (sealed(), "sealing again must give the same list"),
        ],
    )
}
