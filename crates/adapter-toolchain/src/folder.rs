//! Package folders on the file system.

use std::path::Path;
use std::{fs, io};

use application::extensions::{FolderError, PackageFolder};
use domain::extension::PackagePath;

use crate::run::{is_temporary, replace_file};

/// Writes package folders on the file system: each file through a temporary file in the same
/// folder, so that no file is ever half written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Folders;

/// The files that a build writes or removes.
const OURS: [&str; 4] = [
    PackagePath::MANIFEST,
    PackagePath::MODULE,
    PackagePath::LIST,
    PackagePath::SIGNATURE,
];

/// The folders of a theme's package, which a build writes as a whole.
const PRESENTATION: [&str; 2] = ["templates", "assets"];

/// Whether `name` in `folder` is a folder of a package that is there already. One without a manifest
/// beside it is somebody's work, and a link leads elsewhere.
fn of_a_package(folder: &Path, name: &str) -> bool {
    let is_folder = fs::symlink_metadata(folder.join(name)).is_ok_and(|entry| entry.is_dir());
    PRESENTATION.contains(&name) && is_folder && folder.join(PackagePath::MANIFEST).is_file()
}

/// Removes every file below `folder`, whose path in the package is `at`, but for `files`, and the
/// folders that are then empty. Links are removed, and never followed.
fn clear(folder: &Path, at: &str, files: &[(PackagePath, Vec<u8>)]) -> io::Result<()> {
    let entry = |entry: fs::DirEntry| {
        let (path, name) = (entry.path(), entry.file_name());
        let inside = format!("{at}/{}", name.to_string_lossy());
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            clear(&path, &inside, files).map(|()| {
                // One that still has files stays.
                fs::remove_dir(&path).ok();
            })
        } else if files.iter().any(|(file, _)| file.as_str() == inside) {
            Ok(())
        } else {
            fs::remove_file(&path)
        }
    };
    fs::read_dir(folder).and_then(|mut entries| entries.try_for_each(|found| found.and_then(entry)))
}

impl PackageFolder for Folders {
    fn replace(&self, folder: &Path, files: &[(PackagePath, Vec<u8>)]) -> Result<(), FolderError> {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |error: std::io::Error| FolderError::Io {
                path,
                reason: error.to_string(),
            }
        };
        fs::create_dir_all(folder)
            .and_then(|()| fs::read_dir(folder))
            .map_err(io(folder))
            .and_then(|entries| {
                let mut others: Vec<String> = entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    // Another build may be writing the same folder, or was killed while it did.
                    .filter(|name| {
                        !OURS
                            .iter()
                            .any(|our| name == our || is_temporary(name, our))
                            && !of_a_package(folder, name)
                    })
                    .collect();
                others.sort();
                if others.is_empty() {
                    Ok(())
                } else {
                    Err(FolderError::Occupied {
                        folder: folder.to_path_buf(),
                        files: others,
                    })
                }
            })
            .and_then(|()| {
                PRESENTATION
                    .iter()
                    .map(|name| (folder.join(name), name))
                    .filter(|(path, _)| path.exists())
                    .try_for_each(|(path, name)| {
                        clear(&path, name, files)
                            .map(|()| {
                                fs::remove_dir(&path).ok();
                            })
                            .map_err(io(&path))
                    })
            })
            .and_then(|()| {
                files.iter().try_for_each(|(path, bytes)| {
                    let file = path
                        .as_str()
                        .split('/')
                        .fold(folder.to_path_buf(), |whole, part| whole.join(part));
                    file.parent()
                        .map_or(Ok(()), fs::create_dir_all)
                        .and_then(|()| replace_file(&file, bytes))
                        .map_err(io(&file))
                })
            })
            .and_then(|()| {
                [
                    PackagePath::MODULE,
                    PackagePath::LIST,
                    PackagePath::SIGNATURE,
                ]
                .iter()
                .filter(|name| !files.iter().any(|(path, _)| path.as_str() == **name))
                .map(|name| folder.join(name))
                .filter(|path| path.exists())
                .try_for_each(|path| fs::remove_file(&path).map_err(io(&path)))
            })
    }
}
