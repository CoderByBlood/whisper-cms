//! The sources of the protection key (research R5, R6): the platform's credential store, a key
//! file, or the `WHISPER_SECRETS_KEY` variable.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use application::secrets::{KeySource, SecretsError};
use chacha20poly1305::Key;
use chacha20poly1305::aead::Generate;
use domain::secrets::ProtectionKey;
use zeroize::{Zeroize, Zeroizing};

#[cfg_attr(target_vendor = "apple", path = "keys/apple.rs")]
#[cfg_attr(windows, path = "keys/windows.rs")]
#[cfg_attr(
    all(target_os = "linux", not(target_os = "android")),
    path = "keys/linux.rs"
)]
#[cfg_attr(
    not(any(
        target_vendor = "apple",
        windows,
        all(target_os = "linux", not(target_os = "android"))
    )),
    path = "keys/unsupported.rs"
)]
mod platform;

/// The service under which platform keys are saved.
pub const SERVICE: &str = "WhisperCMS secrets";

/// The environment variable that holds the key when `secrets.key = "environment"`.
pub const KEY_VARIABLE: &str = "WHISPER_SECRETS_KEY";

/// The longest key file read: a key, its newline, and some surrounding whitespace.
const MAX_KEY_FILE: u64 = 1024;

/// A new random key from the operating system's secure random number generator.
#[must_use]
pub fn generate_key() -> ProtectionKey {
    let mut random = Key::generate();
    let mut bytes = [0_u8; 32];
    bytes.copy_from_slice(&random);
    random.as_mut_slice().zeroize();
    let key = ProtectionKey::from_bytes(bytes);
    bytes.zeroize();
    key
}

/// The key in the platform's credential store: the macOS and iOS Keychain, Windows Credential
/// Manager, or the Linux Secret Service. Each site directory has its own entry, and a re-key adds
/// a second, pending entry until it is finished. Android has no platform store until feature 41
/// (TD-16).
#[derive(Clone, Debug)]
pub struct PlatformKeys {
    service: String,
    account: String,
}

impl PlatformKeys {
    /// The key of the site in `site_directory`.
    #[must_use]
    pub fn new(site_directory: &Path) -> Self {
        Self {
            service: SERVICE.to_owned(),
            account: site_directory.display().to_string(),
        }
    }

    /// The same key saved under another service name, so tests never touch a real site's key.
    #[must_use]
    pub fn with_service(self, service: &str) -> Self {
        Self {
            service: service.to_owned(),
            ..self
        }
    }

    /// The name of the pending entry.
    fn pending_account(&self) -> String {
        format!("{} (pending)", self.account)
    }

    /// The key saved as `account`, if any.
    fn read(&self, account: &str) -> Result<Option<ProtectionKey>, SecretsError> {
        platform::read(&self.service, account)
            .and_then(|text| text.map(|text| parse(&text, platform::NAME)).transpose())
    }

    /// Saves `key` as `account`, replacing any key saved there.
    fn write(&self, account: &str, key: &ProtectionKey) -> Result<(), SecretsError> {
        // The key's text goes only to the platform store, which holds it encrypted.
        platform::write(&self.service, account, key.to_hex().expose().as_bytes())
    }

    /// Removes the key saved as `account`, if any.
    fn delete(&self, account: &str) -> Result<(), SecretsError> {
        platform::delete(&self.service, account)
    }

    /// Removes every key this source saved; for tests that must leave no entry behind.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`] when the platform store cannot be reached.
    pub fn forget(&self) -> Result<(), SecretsError> {
        self.delete(&self.account)
            .and_then(|()| self.delete(&self.pending_account()))
    }
}

impl KeySource for PlatformKeys {
    fn key(&self) -> Result<ProtectionKey, SecretsError> {
        self.read(&self.account).and_then(|key| {
            key.ok_or(SecretsError::KeyUnavailable {
                reason: format!(
                    "no protection key is saved for this site in {}",
                    platform::NAME
                ),
            })
        })
    }

    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError> {
        self.read(&self.account).and_then(|key| {
            key.map_or_else(
                || {
                    let key = generate_key();
                    self.write(&self.account, &key).map(|()| key)
                },
                Ok,
            )
        })
    }

    fn stage_new(&self) -> Result<ProtectionKey, SecretsError> {
        let key = generate_key();
        self.write(&self.pending_account(), &key).map(|()| key)
    }

    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError> {
        self.read(&self.pending_account())
    }

    fn promote(&self) -> Result<(), SecretsError> {
        let pending = self.pending_account();
        self.read(&pending).and_then(|key| {
            key.map_or(Ok(()), |key| {
                self.write(&self.account, &key)
                    .and_then(|()| self.delete(&pending))
            })
        })
    }
}

/// The key `text` holds, read from `origin`.
fn parse(text: &[u8], origin: &str) -> Result<ProtectionKey, SecretsError> {
    std::str::from_utf8(text)
        .ok()
        .and_then(|text| ProtectionKey::parse_hex(text).ok())
        .ok_or(SecretsError::KeyInvalid {
            origin: origin.to_owned(),
        })
}

/// A key supplied by the operator, which this source never creates or replaces.
trait Supplied {
    /// The key.
    fn supplied(&self) -> Result<ProtectionKey, SecretsError>;
}

/// The key in a file of 64 hexadecimal characters, outside the site directory, such as a mounted
/// container secret. On Unix the file must be readable by its owner only.
#[derive(Clone, Debug)]
pub struct FileKey {
    path: PathBuf,
}

impl FileKey {
    /// The key in the file at `path`.
    #[must_use]
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
        }
    }
}

impl Supplied for FileKey {
    fn supplied(&self) -> Result<ProtectionKey, SecretsError> {
        let path = &self.path;
        let origin = path.display().to_string();
        File::open(path)
            .and_then(|file| {
                let private = private(&file, path);
                let mut text = Zeroizing::new(Vec::new());
                file.take(MAX_KEY_FILE)
                    .read_to_end(&mut text)
                    .map(|_| (private, text))
            })
            .map_err(|error| SecretsError::KeyUnavailable {
                reason: format!("the key file {origin} cannot be read: {error}"),
            })
            .and_then(|(private, text)| private.and_then(|()| parse(&text, &origin)))
    }
}

/// Refuses the key file at `path` when its group or others may read or write it.
#[cfg(unix)]
fn private(file: &File, path: &Path) -> Result<(), SecretsError> {
    use std::os::unix::fs::PermissionsExt;
    let exposed = file
        .metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o077 != 0);
    (!exposed)
        .then_some(())
        .ok_or_else(|| SecretsError::KeyFileExposed {
            path: path.to_path_buf(),
        })
}

/// Windows files have access control lists rather than modes; the site directory's are inherited.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signature as the Unix check, which can refuse the file"
)]
fn private(_: &File, _: &Path) -> Result<(), SecretsError> {
    Ok(())
}

/// The key in the `WHISPER_SECRETS_KEY` variable, read once.
pub struct EnvironmentKey {
    text: Option<Zeroizing<String>>,
}

impl EnvironmentKey {
    /// The key in `value`, the variable's value, or none when it is unset.
    #[must_use]
    pub fn from_variable(value: Option<String>) -> Self {
        Self {
            text: value.map(Zeroizing::new),
        }
    }
}

impl fmt::Debug for EnvironmentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EnvironmentKey([redacted])")
    }
}

impl Supplied for EnvironmentKey {
    fn supplied(&self) -> Result<ProtectionKey, SecretsError> {
        self.text
            .as_ref()
            .ok_or(SecretsError::KeyUnavailable {
                reason: format!("{KEY_VARIABLE} is not set"),
            })
            .and_then(|text| parse(text.as_bytes(), KEY_VARIABLE))
    }
}

/// Implements [`KeySource`] for a supplied source: it never creates, stages, or promotes a key.
macro_rules! supplied_key_source {
    ($source:ty) => {
        impl KeySource for $source {
            fn key(&self) -> Result<ProtectionKey, SecretsError> {
                self.supplied()
            }

            fn key_or_create(&self) -> Result<ProtectionKey, SecretsError> {
                self.supplied()
            }

            fn stage_new(&self) -> Result<ProtectionKey, SecretsError> {
                Err(SecretsError::KeyNotReplaceable)
            }

            fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError> {
                Ok(None)
            }

            fn promote(&self) -> Result<(), SecretsError> {
                Ok(())
            }
        }
    };
}

supplied_key_source!(FileKey);
supplied_key_source!(EnvironmentKey);

/// Any key source, chosen by the `[secrets]` settings; static dispatch, without `dyn`.
#[derive(Debug)]
pub enum AnyKeySource {
    /// The platform's credential store.
    Platform(PlatformKeys),
    /// A key file.
    File(FileKey),
    /// The `WHISPER_SECRETS_KEY` variable.
    Environment(EnvironmentKey),
}

impl KeySource for AnyKeySource {
    fn key(&self) -> Result<ProtectionKey, SecretsError> {
        match self {
            Self::Platform(source) => source.key(),
            Self::File(source) => source.key(),
            Self::Environment(source) => source.key(),
        }
    }

    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError> {
        match self {
            Self::Platform(source) => source.key_or_create(),
            Self::File(source) => source.key_or_create(),
            Self::Environment(source) => source.key_or_create(),
        }
    }

    fn stage_new(&self) -> Result<ProtectionKey, SecretsError> {
        match self {
            Self::Platform(source) => source.stage_new(),
            Self::File(source) => source.stage_new(),
            Self::Environment(source) => source.stage_new(),
        }
    }

    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError> {
        match self {
            Self::Platform(source) => source.pending(),
            Self::File(source) => source.pending(),
            Self::Environment(source) => source.pending(),
        }
    }

    fn promote(&self) -> Result<(), SecretsError> {
        match self {
            Self::Platform(source) => source.promote(),
            Self::File(source) => source.promote(),
            Self::Environment(source) => source.promote(),
        }
    }
}

/// Why a new key file could not be written.
#[derive(Debug, thiserror::Error)]
pub enum NewKeyError {
    /// A file is already there; it is never replaced.
    #[error("{} already exists; a key file is never replaced", path.display())]
    Exists {
        /// The file.
        path: PathBuf,
    },
    /// The file could not be written.
    #[error("the key file {} cannot be written: {reason}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        reason: String,
    },
}

/// Writes a new random key to a new file at `path`, as 64 hexadecimal characters and a newline,
/// readable and writable by its owner only on Unix, and returns the key.
///
/// # Errors
///
/// [`NewKeyError::Exists`] when a file is already at `path`, and [`NewKeyError::Io`] when it
/// cannot be written.
pub fn write_new_key(path: &Path) -> Result<ProtectionKey, NewKeyError> {
    let key = generate_key();
    let text = key.to_hex();
    new_private_file(path)
        .and_then(|mut file| {
            // The key's text goes only to the new key file, which only its owner may read.
            file.write_all(text.expose().as_bytes())
                .and_then(|()| file.write_all(b"\n"))
                .and_then(|()| file.sync_all())
        })
        .map(|()| key)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                NewKeyError::Exists {
                    path: path.to_path_buf(),
                }
            } else {
                NewKeyError::Io {
                    path: path.to_path_buf(),
                    reason: error.to_string(),
                }
            }
        })
}

/// Creates a new file at `path`, failing if one exists; readable by its owner only on Unix.
fn new_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
