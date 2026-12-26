//! The conformance suite of the `PackageFolder` port.

use std::path::Path;

use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;

use super::verdict;

/// Checks that writing a package to `folder`, where nothing is yet, makes it hold the files; that
/// writing it again removes a list of files and a signature that `put` left there, and every template,
/// asset, and module that is not written again; and that a folder with any other file is refused, naming the
/// folder and the file, and is left unchanged. `put` writes a file in `folder` as something other than
/// the port would, and `read` reads one.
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
    let theme = |more: &[&str]| -> Vec<(PackagePath, Vec<u8>)> {
        let more = more.iter().filter_map(|path| PackagePath::new(path).ok());
        let more = more.map(|path| (path.clone(), path.as_str().as_bytes().to_vec()));
        package(b"\0asm2").into_iter().chain(more).collect()
    };
    let has = |path: &str| read(path).as_deref() == Some(path.as_bytes());
    let (page, part, style) = ("templates/a.html", "templates/parts/b.html", "assets/a.css");
    let nested = writer.replace(folder, &theme(&[page, part, style])) == Ok(())
        && [page, part, style].into_iter().all(has);
    put("templates/old.html", b"stale");
    let exact = writer.replace(folder, &theme(&[page])) == Ok(())
        && has(page)
        && [part, style, "templates/old.html"]
            .into_iter()
            .all(|path| read(path).is_none());
    let bare = writer.replace(folder, &theme(&[])) == Ok(()) && read(page).is_none();
    let child: Vec<_> = { theme(&[page]).into_iter() }
        .filter(|(path, _)| path.as_str() != PackagePath::MODULE)
        .collect();
    let without = writer.replace(folder, &child) == Ok(())
        && has(page)
        && read(PackagePath::MODULE).is_none();
    let again = writer.replace(folder, &package(b"\0asm2")) == Ok(()) && holds(b"\0asm2");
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
                nested,
                "writing must make the folders of templates and assets",
            ),
            (
                exact && bare,
                "writing must remove the templates and assets that it is not given",
            ),
            (
                without && again,
                "writing must remove a module that it is not given",
            ),
            (
                occupied,
                "a folder with another file must be refused, naming it",
            ),
            (kept, "a refused folder must be left as it was"),
        ],
    )
}
