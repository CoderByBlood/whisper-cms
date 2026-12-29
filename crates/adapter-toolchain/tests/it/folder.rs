//! What `Folders` says when the file system refuses, and which files of others it accepts.

use std::fs;
use std::path::Path;

use adapter_toolchain::Folders;
use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;

use crate::support::{scratch, write};

fn package() -> Result<Vec<(PackagePath, Vec<u8>)>, String> {
    [PackagePath::MANIFEST, PackagePath::MODULE]
        .into_iter()
        .map(|path| {
            PackagePath::new(path)
                .map(|path| (path, b"schema = 1\n".to_vec()))
                .map_err(|error| error.to_string())
        })
        .collect()
}

/// The path of the error of writing a package into `folder`, if writing failed.
fn refused_at(folder: &Path) -> Result<Option<std::path::PathBuf>, String> {
    let written = Folders.replace(folder, &package()?);
    Ok(written.err().and_then(|error| match error {
        FolderError::Io { path, reason } => (!reason.is_empty()).then_some(path),
        FolderError::Occupied { .. } => None,
    }))
}

#[test]
fn a_folder_that_cannot_be_made_or_written_is_named() -> Result<(), String> {
    let root = scratch()?;
    let file = root.path().join("file");
    write(root.path(), &[("file", "not a folder")])?;
    assert_eq!(
        refused_at(&file)?,
        Some(file.clone()),
        "a file where the folder is"
    );
    let blocked = root.path().join("blocked");
    let manifest = blocked.join(PackagePath::MANIFEST);
    fs::create_dir_all(&manifest).map_err(|error| error.to_string())?;
    assert_eq!(
        refused_at(&blocked)?,
        Some(manifest),
        "a folder where the manifest is"
    );
    let names: Vec<String> = fs::read_dir(&blocked)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, [PackagePath::MANIFEST], "no temporary file is left");
    let sealed = root.path().join("sealed");
    let list = sealed.join(PackagePath::LIST);
    fs::create_dir_all(&list).map_err(|error| error.to_string())?;
    assert_eq!(
        refused_at(&sealed)?,
        Some(list),
        "a folder where the list is"
    );
    Ok(())
}

#[test]
fn temporary_files_of_another_build_are_no_reason_to_refuse() -> Result<(), String> {
    let root = scratch()?;
    // One that is running, and one that was killed.
    let theirs = [".module.wasm-83517-1.tmp", ".extension.toml-7-0.tmp"];
    write(root.path(), &theirs.map(|name| (name, "a part")))?;
    let written = Folders.replace(root.path(), &package()?);
    assert_eq!(written, Ok(()));
    for name in theirs {
        assert!(root.path().join(name).is_file(), "{name} is not ours");
    }
    Ok(())
}

#[test]
fn files_that_only_look_like_temporary_ones_are_refused() -> Result<(), String> {
    for name in [
        "module.wasm-1-1.tmp",
        ".module.wasm",
        ".module.wasm.tmp",
        ".module.wasm-1.tmp",
        ".module.wasm-1-.tmp",
        ".module.wasm-1-x.tmp",
        ".module.wasm-1-1.bak",
        ".notes.txt-1-1.tmp",
    ] {
        let root = scratch()?;
        write(root.path(), &[(name, "mine")])?;
        let written = Folders.replace(root.path(), &package()?);
        let occupied = FolderError::Occupied {
            folder: root.path().to_path_buf(),
            files: vec![name.to_owned()],
        };
        assert_eq!(written, Err(occupied), "{name}");
    }
    Ok(())
}

/// A folder of presentation is one of a package only if the package is there: otherwise it is somebody's work.
#[test]
fn a_folder_of_templates_without_a_package_is_refused() -> Result<(), String> {
    for name in ["templates", "assets"] {
        let root = scratch()?;
        let theirs = root.path().join(name);
        fs::create_dir_all(&theirs).map_err(|error| error.to_string())?;
        write(&theirs, &[("mine.html", "mine")])?;
        let occupied = FolderError::Occupied {
            folder: root.path().to_path_buf(),
            files: vec![name.to_owned()],
        };
        assert_eq!(Folders.replace(root.path(), &package()?), Err(occupied));
        assert!(theirs.join("mine.html").is_file(), "{name}");
    }
    Ok(())
}
