//! The `PackageFiles` and `PackageSeal` ports over the file system: lists and reads the folder of an
//! extension package within its limits, and writes the list of its files for signing
//! (specs/020-extension-packages).

use std::fs;
use std::io;
use std::path::Path;

use application::configuration::{ReadError, WriteError};
use application::content::ContentFiles as _;
use application::extensions::{Entries, PackageFiles, PackageSeal};
use domain::extension::{FileList, PackagePath};

use crate::content::{ContentDirectory, walk};
use crate::files::{read_error, write_error};

/// Extension packages in folders of the local file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct PackageFolder;

impl PackageFiles for PackageFolder {
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError> {
        walk(root, most)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        let metadata = fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
        // Reading a pipe would wait for someone to write to it.
        if !metadata.is_file() && !metadata.is_symlink() {
            return Err(ReadError::Unreadable {
                reason: "it is not a file".to_owned(),
            });
        }
        ContentDirectory.read(path, limit)
    }
}

impl PackageSeal for PackageFolder {
    fn seal(&self, folder: &Path, list: &FileList) -> Result<(), WriteError> {
        let signature = folder.join(PackagePath::SIGNATURE);
        fs::remove_file(&signature)
            .or_else(|e| match e.kind() {
                io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
            .map_err(|e| write_error(&signature, &e))?;
        let path = folder.join(PackagePath::LIST);
        fs::write(&path, list.text()).map_err(|e| write_error(&path, &e))
    }
}
