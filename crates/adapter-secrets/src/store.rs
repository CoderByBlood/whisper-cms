//! The store file in the site directory, replaced atomically under a lock (research R3, R4).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use application::secrets::{SecretsError, SecretsStore};
use domain::secrets::{ProtectionKey, Secrets};
use tempfile::NamedTempFile;

use crate::format::{self, FormatError};

/// The directory of the secrets store, inside the site directory, beside `repository/`.
pub const DIRECTORY: &str = "secrets";

/// The store file, inside [`DIRECTORY`].
pub const STORE_FILE: &str = "store";

/// The lock file, inside [`DIRECTORY`], held while a change is made.
const LOCK_FILE: &str = "lock";

/// A step of writing a new store after which a crash test stops (SC-006).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interruption {
    /// After the new store is written to a temporary file, before it is synced.
    AfterWrite,
    /// After the temporary file is synced, before it is renamed over the store.
    AfterSync,
    /// After the rename, before the directory is synced.
    AfterRename,
}

/// The encrypted secrets store of one site directory: `<site directory>/secrets/store`, never
/// inside the repository's working copy (FR-002). Changes are written to a temporary file,
/// synced, and renamed over the store under an exclusive lock, so a crash leaves the old store or
/// the new one, and no change is lost to a concurrent one (FR-005). The directory and the store
/// are readable by their owner only on Unix (FR-008).
#[derive(Clone, Debug)]
pub struct FileSecretsStore {
    directory: PathBuf,
    interruption: Option<Interruption>,
}

impl FileSecretsStore {
    /// The store of the site in `site_directory`.
    #[must_use]
    pub fn new(site_directory: &Path) -> Self {
        Self {
            directory: site_directory.join(DIRECTORY),
            interruption: None,
        }
    }

    /// A store whose every update stops with [`SecretsError::Io`] at `step`, as a crash there
    /// would; for crash tests only, never for binaries.
    #[must_use]
    pub fn interrupted(site_directory: &Path, step: Interruption) -> Self {
        Self {
            interruption: Some(step),
            ..Self::new(site_directory)
        }
    }

    /// The store file.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.directory.join(STORE_FILE)
    }

    /// The store's bytes, or `None` when it does not exist. Warns when others may read it.
    fn read(&self) -> Result<Option<Vec<u8>>, SecretsError> {
        let path = self.path();
        match File::open(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            opened => opened
                .and_then(|file| {
                    warn_if_exposed(&file, &path);
                    let mut bytes = Vec::new();
                    file.take(format::MAX_FILE + 1)
                        .read_to_end(&mut bytes)
                        .map(|_| bytes)
                })
                .map(Some)
                .map_err(|error| io_error(&path, &error)),
        }
    }

    /// The secrets, opened with `key`; an empty set when there is no store.
    fn secrets(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError> {
        self.read().and_then(|bytes| {
            bytes.map_or(Ok(Secrets::default()), |bytes| {
                format::open(&bytes, key).map_err(|error| self.format_error(error))
            })
        })
    }

    /// The error for a store whose bytes are wrong.
    fn format_error(&self, error: FormatError) -> SecretsError {
        let reason = match error {
            FormatError::WrongKey => return SecretsError::WrongKey,
            FormatError::Version(version) => return SecretsError::UnsupportedVersion { version },
            FormatError::NotAStore => "it is not a WhisperCMS secrets store, or it is truncated",
            FormatError::Altered => "its authentication tag does not match its contents",
            FormatError::Malformed => "its contents are authentic but do not describe a valid set",
        };
        SecretsError::Damaged {
            path: self.path(),
            reason: reason.to_owned(),
        }
    }

    /// Creates the store's directory, readable by its owner only, and takes the exclusive lock.
    fn lock(&self) -> Result<File, SecretsError> {
        let lock = self.directory.join(LOCK_FILE);
        create_private_directory(&self.directory)
            .and_then(|()| {
                let mut options = OpenOptions::new();
                options.create(true).truncate(false).write(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                options.open(&lock)
            })
            .and_then(|file| file.lock().map(|()| file))
            .map_err(|error| io_error(&lock, &error))
    }

    /// Replaces the store with `secrets` sealed with `key`: a temporary file, synced, renamed over
    /// the store, then the directory synced.
    fn replace(&self, secrets: &Secrets, key: &ProtectionKey) -> Result<(), SecretsError> {
        let path = self.path();
        let bytes = format::seal(secrets, key);
        NamedTempFile::new_in(&self.directory)
            .and_then(|mut file| file.write_all(&bytes).map(|()| file))
            .and_then(|file| self.stop(Interruption::AfterWrite).map(|()| file))
            .and_then(|file| file.as_file().sync_all().map(|()| file))
            .and_then(|file| self.stop(Interruption::AfterSync).map(|()| file))
            .and_then(|file| file.persist(&path).map_err(io::Error::from))
            .and_then(|_| self.stop(Interruption::AfterRename))
            .and_then(|()| sync_directory(&self.directory))
            .map_err(|error| io_error(&path, &error))
    }

    /// Stops here, as a crash would, when this is the step the store is told to stop at.
    fn stop(&self, step: Interruption) -> io::Result<()> {
        if self.interruption == Some(step) {
            Err(io::Error::other(format!(
                "interrupted {step:?} for a crash test"
            )))
        } else {
            Ok(())
        }
    }
}

impl SecretsStore for FileSecretsStore {
    fn exists(&self) -> Result<bool, SecretsError> {
        let path = self.path();
        path.try_exists().map_err(|error| io_error(&path, &error))
    }

    fn check_key(&self, key: &ProtectionKey) -> Result<bool, SecretsError> {
        self.read().and_then(|bytes| {
            bytes.map_or(Ok(true), |bytes| {
                format::header(&bytes)
                    .map(|header| header.check.matches(key))
                    .map_err(|error| self.format_error(error))
            })
        })
    }

    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError> {
        self.secrets(key)
    }

    fn update<T>(
        &self,
        key: &ProtectionKey,
        seal_with: &ProtectionKey,
        change: impl FnOnce(&mut Secrets) -> Result<T, SecretsError>,
    ) -> Result<T, SecretsError> {
        // Written without branches of its own, so the success path covers it whatever `T` is.
        self.lock().and_then(|lock| {
            self.secrets(key)
                .and_then(|mut secrets| {
                    change(&mut secrets)
                        .and_then(|output| self.replace(&secrets, seal_with).map(|()| output))
                })
                .inspect(|_| drop(lock))
        })
    }
}

/// The error for an I/O failure at `path`.
fn io_error(path: &Path, error: &io::Error) -> SecretsError {
    SecretsError::Io {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

/// Creates `directory` and its parents; on Unix the directory itself is readable by its owner
/// only.
#[cfg(unix)]
fn create_private_directory(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)
}

/// Creates `directory` and its parents; it inherits the site directory's access control.
#[cfg(not(unix))]
fn create_private_directory(directory: &Path) -> io::Result<()> {
    fs::create_dir_all(directory)
}

/// Makes the rename in `directory` durable.
#[cfg(unix)]
fn sync_directory(directory: &Path) -> io::Result<()> {
    File::open(directory).and_then(|directory| directory.sync_all())
}

/// Windows makes a rename durable without syncing the directory, which it cannot open as a file.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signature as the Unix function it stands in for"
)]
fn sync_directory(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Warns when the store may be read by its group or others: the key, not the file mode, keeps the
/// secrets safe, so this is a warning and not a refusal (research R4).
#[cfg(unix)]
fn warn_if_exposed(file: &File, path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let exposed = file
        .metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o077 != 0);
    if exposed {
        tracing::warn!(
            path = %path.display(),
            "the secrets store may be read by its group or by others; make it readable by its \
             owner only (chmod 600)"
        );
    }
}

/// Windows files inherit the site directory's access control; there is no mode to check.
#[cfg(not(unix))]
fn warn_if_exposed(_: &File, _: &Path) {}
