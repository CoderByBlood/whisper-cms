//! The key files that `WhisperCMS` makes by itself (specs/088-one-key-file/data-model.md, *Files*).

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use application::secrets::{KeySource, NewKey, SecretsError};
use domain::secrets::{ProtectionKey, StoreId};

use super::privacy::user;
use super::{KEY_VARIABLE, Privacy, ReadError, read_key, warn_if_inside, write_key};
use crate::store::{create_private_directory, sync_directory};

/// The keys of the stores of one user, each in a file of its own that is named after its store, in one folder.
/// A new key of a change is beside the current one until it takes its place.
#[derive(Clone, Debug)]
pub struct StandardKeys {
    folder: Option<PathBuf>,
    site: PathBuf,
    privacy: Privacy,
}

impl StandardKeys {
    /// The keys in `folder`, for the site in `site_directory`. Without a folder, as for a user without a home,
    /// there is none and none can be made.
    #[must_use]
    pub fn new(folder: Option<PathBuf>, site_directory: &Path) -> Self {
        Self {
            folder,
            site: site_directory.to_path_buf(),
            privacy: Privacy::default(),
        }
    }

    /// The same keys, with other programs of Windows, for tests.
    #[cfg(windows)]
    #[must_use]
    pub fn with_privacy(self, privacy: Privacy) -> Self {
        Self { privacy, ..self }
    }

    /// Where the keys of `store` are.
    fn files(&self, store: StoreId) -> Result<Files, SecretsError> {
        self.folder
            .as_ref()
            .map(|folder| Files {
                folder: folder.clone(),
                current: folder.join(format!("{store}.key")),
                pending: folder.join(format!("{store}.pending")),
            })
            .ok_or_else(|| {
                unavailable(format!(
                    "this user has no home directory to keep one in; name a file in `secrets.key_file`, or set \
                     `secrets.key = \"environment\"` and {KEY_VARIABLE}"
                ))
            })
    }

    /// Writes a new key to the new file `file`, one of `files`.
    fn make(&self, files: &Files, file: &Path) -> Result<NewKey, SecretsError> {
        create_private_directory(&files.folder)
            .and_then(|()| write_key(&self.privacy, file))
            .and_then(|key| sync_directory(&files.folder).map(|()| key))
            .map(|key| {
                warn_if_inside(file, &self.site);
                NewKey {
                    key,
                    place: Some(files.current.display().to_string()),
                }
            })
            .map_err(|error| unmade(file, &error))
    }
}

/// The files of the keys of one store.
struct Files {
    folder: PathBuf,
    current: PathBuf,
    pending: PathBuf,
}

/// The error of a key that cannot be had, for `reason`.
fn unavailable(reason: impl fmt::Display) -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: reason.to_string(),
    }
}

/// The error of a key file that cannot be written.
fn unmade(file: &Path, error: &io::Error) -> SecretsError {
    unavailable(format!(
        "the key file {} cannot be written: {error}",
        file.display()
    ))
}

impl KeySource for StandardKeys {
    fn key(&self, store: Option<StoreId>) -> Result<ProtectionKey, SecretsError> {
        store
            .ok_or_else(|| {
                unavailable(
                    "an earlier version made this store, and its key may be in the Keychain, the Credential \
                     Manager, or the Secret Service, which this version does not read; remove `secrets/store` \
                     in the site directory and enter the secrets again",
                )
            })
            .and_then(|store| self.files(store))
            .and_then(|files| {
                let file = files.current;
                read_key(&self.privacy, &file, &self.site).map_err(|error| match error {
                    ReadError::Io(error) => unavailable(format!(
                        "{} cannot be read by {}: {error}; bring it back from a backup, or run this as the \
                         user who stored the secrets",
                        file.display(),
                        user()
                    )),
                    ReadError::Refused(error) => error,
                })
            })
    }

    fn create(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        self.files(store)
            .and_then(|files| self.make(&files, &files.current))
    }

    fn stage(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        self.files(store).and_then(|files| {
            // One that is there already opens nothing. That it cannot be removed shows when the new one is made.
            let _ = fs::remove_file(&files.pending);
            self.make(&files, &files.pending)
        })
    }

    fn pending(&self, store: StoreId) -> Result<Option<ProtectionKey>, SecretsError> {
        self.files(store).and_then(|files| {
            match read_key(&self.privacy, &files.pending, &self.site) {
                Err(ReadError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(ReadError::Io(error)) => Err(unavailable(format!(
                    "{} cannot be read: {error}",
                    files.pending.display()
                ))),
                Err(ReadError::Refused(error)) => Err(error),
                Ok(key) => Ok(Some(key)),
            }
        })
    }

    fn promote(&self, store: StoreId) -> Result<(), SecretsError> {
        self.files(store)
            .and_then(|files| match fs::rename(&files.pending, &files.current) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                renamed => renamed
                    .and_then(|()| sync_directory(&files.folder))
                    .map_err(|error| unmade(&files.current, &error)),
            })
    }
}
