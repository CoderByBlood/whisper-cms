//! The conformance suite of the `ContentFiles` port.

use std::path::{Path, PathBuf};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind};
use application::repository::Beginning;

use super::verdict;

/// What a content folder holds, for [`check`].
pub struct Tree<'a> {
    /// The folder.
    pub root: &'a Path,
    /// Every entry below it that is not a folder, with its path relative to `root`, in any order.
    pub entries: Vec<ContentEntry>,
    /// The bytes of each regular file among `entries`, by relative path.
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// A path at which nothing exists.
    pub missing: &'a Path,
    /// A link to a folder, if the implementation can hold one.
    pub linked_root: Option<&'a Path>,
    /// A regular file outside `root`.
    pub file_root: &'a Path,
}

/// Checks through the port only that listing `tree.root` gives exactly `tree.entries`, in order
/// of path component by component; that a missing root, a linked root, and a file root are
/// refused with `NotFound`, `IsLink`, and `Unreadable`; that each file reads back as its bytes,
/// within a limit of exactly its size and not one byte less; that links and missing files are
/// refused when read; that the beginning of each file is that of its bytes, with the size of the whole, and
/// links and missing files have none; and that listing and reading change nothing.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(files: &impl ContentFiles, tree: &Tree<'_>) -> Result<(), String> {
    let mut expected = tree.entries.clone();
    expected.sort_by(|a, b| a.path.cmp(&b.path));
    let listed = files.entries(tree.root);
    let in_order = listed.as_ref() == Ok(&expected);
    let missing = files.entries(tree.missing) == Err(ReadError::NotFound)
        && files.read(tree.missing, u64::MAX) == Err(ReadError::NotFound);
    let linked = tree
        .linked_root
        .is_none_or(|link| files.entries(link) == Err(ReadError::IsLink));
    let file_root = matches!(
        files.entries(tree.file_root),
        Err(ReadError::Unreadable { .. })
    );
    let read = tree.files.iter().all(|(path, bytes)| {
        let path = tree.root.join(path);
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        files.read(&path, size).as_ref() == Ok(bytes)
            && (size == 0
                || files.read(&path, size - 1) == Err(ReadError::TooLarge { limit: size - 1 }))
    });
    let links = tree
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Link)
        .all(|entry| files.read(&tree.root.join(&entry.path), u64::MAX) == Err(ReadError::IsLink));
    let beginning = |(path, bytes): &(PathBuf, Vec<u8>)| {
        let path = tree.root.join(path);
        [0, 1, bytes.len(), bytes.len() + 1]
            .iter()
            .all(|most| files.beginning(&path, *most) == Ok(Beginning::of(bytes.clone(), *most)))
    };
    let begins = tree.files.iter().all(beginning);
    let no_beginning =
        |path: &Path, error: &ReadError| files.beginning(path, 1).as_ref() == Err(error);
    let refused = no_beginning(tree.missing, &ReadError::NotFound)
        && tree.entries.iter().all(|entry| {
            entry.kind != EntryKind::Link
                || no_beginning(&tree.root.join(&entry.path), &ReadError::IsLink)
        });
    let unchanged = files.entries(tree.root) == listed;
    verdict(
        "ContentFiles",
        [
            (
                in_order,
                "listing a folder must give every entry below it that is not a folder, in order of path",
            ),
            (
                missing,
                "listing or reading a missing path must fail with NotFound",
            ),
            (linked, "listing a linked folder must fail with IsLink"),
            (file_root, "listing a file must fail with Unreadable"),
            (
                read,
                "a file must read back as its bytes, and be refused with TooLarge over the limit",
            ),
            (links, "reading a link must fail with IsLink"),
            (
                begins,
                "the beginning of a file must be its first bytes, with the size of the whole file",
            ),
            (
                refused,
                "the beginning of a link must fail with IsLink, and that of a missing file with NotFound",
            ),
            (unchanged, "listing and reading must change nothing"),
        ],
    )
}
