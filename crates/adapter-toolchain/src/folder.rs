//! Package folders on the file system.

use std::fs;
use std::path::Path;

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
                files.iter().try_for_each(|(path, bytes)| {
                    let file = folder.join(path.as_str());
                    replace_file(&file, bytes).map_err(io(&file))
                })
            })
            .and_then(|()| {
                [PackagePath::LIST, PackagePath::SIGNATURE]
                    .iter()
                    .map(|name| folder.join(name))
                    .filter(|path| path.exists())
                    .try_for_each(|path| fs::remove_file(&path).map_err(io(&path)))
            })
    }
}
