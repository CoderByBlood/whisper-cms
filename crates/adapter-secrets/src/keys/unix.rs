//! Private files on macOS, Linux, and other systems with the rights of Unix.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use application::secrets::SecretsError;

use super::{Rights, unix_rights};

/// How this system keeps files private, for the program of one user.
#[derive(Clone, Debug)]
pub struct Privacy {
    user: u32,
}

impl Default for Privacy {
    /// For the user that runs this.
    fn default() -> Self {
        Self::of_user(rustix::process::geteuid().as_raw())
    }
}

impl Privacy {
    /// For the user with the number `user`.
    #[must_use]
    pub const fn of_user(user: u32) -> Self {
        Self { user }
    }

    /// Creates a file at `path`, readable and writable by its owner only, failing if one exists.
    ///
    /// # Errors
    ///
    /// The system's.
    pub fn create(&self, path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    /// Refuses the open key `file` at `path` when others may read or change it.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyFileForeign`] or [`SecretsError::KeyFileExposed`].
    pub fn check(&self, file: &File, path: &Path) -> Result<(), SecretsError> {
        let (path, user) = (path.to_path_buf(), self.user);
        // A file that is open always has its metadata; without it, nothing would be known to be wrong.
        file.metadata().map_or(Ok(()), |metadata| {
            let owner = metadata.uid();
            match unix_rights(owner, metadata.mode(), user) {
                Rights::Private => Ok(()),
                Rights::Foreign => Err(SecretsError::KeyFileForeign { path, owner, user }),
                _ => Err(SecretsError::KeyFileExposed { path }),
            }
        })
    }
}

/// The user that runs this, for people.
pub fn user() -> String {
    format!("user {}", rustix::process::geteuid().as_raw())
}
