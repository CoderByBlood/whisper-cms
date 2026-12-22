//! The fake `PackageFolder` against its conformance suite (specs/024-extension-sdk).

use std::path::Path;

use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;
use testkit::conformance::folder::check;
use testkit::fakes::MemoryFolder;

#[test]
fn the_memory_folder_conforms() -> Result<(), String> {
    let fake = MemoryFolder::default();
    let folder = Path::new("/project/package");
    check(
        &fake,
        folder,
        |path, bytes| fake.put(folder, path, bytes),
        |path| fake.file(folder, path),
    )?;
    assert_eq!(
        fake.paths(folder),
        ["extension.toml", "module.wasm", "notes.txt"]
    );
    assert_eq!(fake.paths(Path::new("/elsewhere")), Vec::<String>::new());
    assert_eq!(fake.file(Path::new("/elsewhere"), "module.wasm"), None);
    Ok(())
}

#[test]
fn a_failing_folder_writes_nothing() -> Result<(), String> {
    let fake = MemoryFolder::failing();
    let folder = Path::new("/package");
    let module = PackagePath::new(PackagePath::MODULE).map_err(|error| error.to_string())?;
    assert_eq!(
        fake.replace(folder, &[(module, b"\0asm".to_vec())]),
        Err(FolderError::Io {
            path: folder.to_path_buf(),
            reason: "the disk is full".to_owned()
        })
    );
    assert_eq!(fake.paths(folder), Vec::<String>::new());
    Ok(())
}

#[test]
fn templates_without_a_manifest_are_no_package_s() -> Result<(), String> {
    let fake = MemoryFolder::default();
    let folder = Path::new("/package");
    fake.put(folder, "templates/mine.html", b"mine");
    let module = PackagePath::new(PackagePath::MODULE).map_err(|error| error.to_string())?;
    let occupied = FolderError::Occupied {
        folder: folder.to_path_buf(),
        files: vec!["templates/mine.html".to_owned()],
    };
    assert_eq!(fake.replace(folder, &[(module, Vec::new())]), Err(occupied));
    Ok(())
}

/// Writes nothing, and says it did.
struct Idle;

impl PackageFolder for Idle {
    fn replace(&self, _: &Path, _: &[(PackagePath, Vec<u8>)]) -> Result<(), FolderError> {
        Ok(())
    }
}

#[test]
fn the_suite_names_every_rule_that_does_not_hold() {
    let error = check(&Idle, Path::new("/package"), |_, _| {}, |_| None).err();
    let rules = error
        .as_deref()
        .map_or(0, |text| text.matches("must").count());
    assert_eq!(rules, 6, "{error:?}");
}
