//! What `Folders` says when the file system refuses.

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
