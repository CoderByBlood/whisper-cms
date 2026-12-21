//! The conformance suite of the `PackageFolder` port.

use std::path::Path;

use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;

use super::verdict;

/// Checks that writing a package to `folder`, where nothing is yet, makes it hold the files; that
/// writing it again removes a list of files and a signature that `put` left there; and that a
/// folder with any other file is refused, naming the folder and the file, and is left unchanged. `put` writes a file in `folder` as something
/// other than the port would, and `read` reads one.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(
    writer: &impl PackageFolder,
    folder: &Path,
    put: impl Fn(&str, &[u8]),
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<(), String> {
    let package = |module: &[u8]| -> Vec<(PackagePath, Vec<u8>)> {
        [
            (PackagePath::MANIFEST, b"schema = 1\n".to_vec()),
            (PackagePath::MODULE, module.to_vec()),
        ]
        .into_iter()
        .filter_map(|(path, bytes)| PackagePath::new(path).ok().zip(Some(bytes)))
        .collect()
    };
    let holds = |module: &[u8]| {
        read(PackagePath::MANIFEST).as_deref() == Some(b"schema = 1\n".as_slice())
            && read(PackagePath::MODULE).as_deref() == Some(module)
    };
    let created = writer.replace(folder, &package(b"\0asm1")) == Ok(()) && holds(b"\0asm1");
    put(PackagePath::LIST, b"stale");
    put(PackagePath::SIGNATURE, b"stale");
    let replaced = writer.replace(folder, &package(b"\0asm2")) == Ok(()) && holds(b"\0asm2");
    let unsealed = read(PackagePath::LIST).is_none() && read(PackagePath::SIGNATURE).is_none();
    put("notes.txt", b"mine");
    let occupied = writer.replace(folder, &package(b"\0asm3"))
        == Err(FolderError::Occupied {
            folder: folder.to_path_buf(),
            files: vec!["notes.txt".to_owned()],
        });
    let kept = holds(b"\0asm2") && read("notes.txt").as_deref() == Some(b"mine".as_slice());
    verdict(
        "PackageFolder",
        [
            (created, "writing must create the folder with the files"),
            (replaced, "writing again must replace the files"),
            (
                unsealed,
                "writing must remove a stale list of files and signature",
            ),
            (
                occupied,
                "a folder with another file must be refused, naming it",
            ),
            (kept, "a refused folder must be left as it was"),
        ],
    )
}
