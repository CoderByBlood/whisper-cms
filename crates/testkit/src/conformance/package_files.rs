//! The conformance suite of the `PackageFiles` port.

use std::path::Path;

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles};
use application::extensions::{Entries, PackageFiles};
use application::repository::Beginning;

use super::content_files::{self, Tree};
use super::verdict;

/// The port, read as content files are.
struct AsContent<'a, F>(&'a F);

impl<F: PackageFiles> ContentFiles for AsContent<'_, F> {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        self.0
            .entries(root, usize::MAX)
            .map(|entries| entries.found)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.0.read(path, limit)
    }

    /// The port has no such method: what it reads, cut.
    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        { self.read(path, u64::MAX) }.map(|bytes| Beginning::of(bytes, most))
    }
}

/// Checks through the port only that `files` lists and reads `tree` as
/// [`content_files::check`] says; and that a listing is complete exactly when neither the entries nor
/// the `folders` below the root, the root not counted, are more than were asked for. `tree` must have
/// an entry and a folder.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(files: &impl PackageFiles, tree: &Tree<'_>, folders: usize) -> Result<(), String> {
    content_files::check(&AsContent(files), tree)
        .map_err(|error| error.replace("ContentFiles", "PackageFiles"))
        .and_then(|()| check_complete(files, tree, folders))
}

/// Checks when a listing is complete.
fn check_complete(
    files: &impl PackageFiles,
    tree: &Tree<'_>,
    folders: usize,
) -> Result<(), String> {
    let complete = |most| {
        let listed: Result<Entries, _> = files.entries(tree.root, most);
        listed.map(|entries| (entries.complete, entries.found.len() <= most))
    };
    let enough = tree.entries.len().max(folders);
    verdict(
        "PackageFiles",
        [
            (
                complete(enough) == Ok((true, true)),
                "a listing of as many entries and folders as were asked for must be complete",
            ),
            (
                complete(enough - 1) == Ok((false, true)),
                "a listing of more than were asked for must stop and not be complete",
            ),
        ],
    )
}
