//! The sources of the protection key (specs/088-one-key-file/research.md): a key file that `WhisperCMS` makes, the
//! operator's own, or the `WHISPER_SECRETS_KEY` variable.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use application::secrets::{KeySource, NewKey, SecretsError};
use chacha20poly1305::Key;
use chacha20poly1305::aead::Generate;
use domain::secrets::{ProtectionKey, StoreId};
use zeroize::{Zeroize, Zeroizing};

#[cfg_attr(unix, path = "keys/unix.rs")]
#[cfg_attr(windows, path = "keys/windows.rs")]
mod privacy;
mod rights;
mod standard;

pub use privacy::Privacy;
pub use rights::{Rights, unix_rights, windows_rights};
pub use standard::StandardKeys;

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

/// Reads the key in the file at `path`, for the site in `site`. Others may not read it: that is refused, or on
/// Windows warned of. A key in the site's folder is warned of too.
fn read_key(privacy: &Privacy, path: &Path, site: &Path) -> Result<ProtectionKey, ReadError> {
    let mut text = Zeroizing::new(Vec::new());
    File::open(path)
        .map_err(ReadError::Io)
        .and_then(|file| {
            privacy
                .check(&file, path)
                .map_err(ReadError::Refused)
                .map(|()| file)
        })
        .and_then(|file| {
            let read = file.take(MAX_KEY_FILE).read_to_end(&mut text);
            read.map_err(ReadError::Io)
        })
        .and_then(|_| {
            warn_if_inside(path, site);
            parse(&text, &path.display().to_string()).map_err(ReadError::Refused)
        })
}

/// Why no key was read.
enum ReadError {
    /// The file cannot be read.
    Io(io::Error),
    /// It can, and is refused.
    Refused(SecretsError),
}

/// Warns when the key at `path` is really in the folder `site`, also through a link: a copy of that folder then
/// carries the key with the secrets.
fn warn_if_inside(path: &Path, site: &Path) {
    let inside = path
        .canonicalize()
        .and_then(|path| site.canonicalize().map(|site| path.starts_with(site)));
    if inside.is_ok_and(|inside| inside) {
        tracing::warn!(
            path = %path.display(),
            "the protection key is in the site directory, so every copy of that directory carries the key \
             with the secrets; keep it elsewhere"
        );
    }
}

/// The operator's own key in a file of 64 hexadecimal characters, outside the site directory, such as a mounted
/// container secret. On macOS and Linux, [`unix_rights`] says which file is accepted.
#[derive(Clone, Debug)]
pub struct FileKey {
    path: PathBuf,
    site: PathBuf,
}

impl FileKey {
    /// The key in the file at `path`, for the site in `site_directory`.
    #[must_use]
    pub fn new(path: &Path, site_directory: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            site: site_directory.to_path_buf(),
        }
    }
}

impl Supplied for FileKey {
    fn supplied(&self) -> Result<ProtectionKey, SecretsError> {
        read_key(&Privacy::default(), &self.path, &self.site).map_err(|error| match error {
            ReadError::Io(error) => SecretsError::KeyUnavailable {
                reason: format!(
                    "the key file {} cannot be read: {error}; `whisper secret new-key` makes one",
                    self.path.display()
                ),
            },
            ReadError::Refused(error) => error,
        })
    }
}

/// Whether the group of `file`, which holds the key of a certificate, or others may read or write it.
#[cfg(unix)]
pub(crate) fn exposed(file: &File) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o077 != 0)
}

/// Windows files have access control lists rather than modes; those of the directory are inherited.
#[cfg(not(unix))]
pub(crate) const fn exposed(_: &File) -> bool {
    false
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

/// Implements [`KeySource`] for a supplied source: it never makes or changes a key.
macro_rules! supplied_key_source {
    ($source:ty) => {
        impl KeySource for $source {
            fn key(&self, _: Option<StoreId>) -> Result<ProtectionKey, SecretsError> {
                self.supplied()
            }

            fn create(&self, _: StoreId) -> Result<NewKey, SecretsError> {
                self.supplied().map(|key| NewKey { key, place: None })
            }

            fn stage(&self, _: StoreId) -> Result<NewKey, SecretsError> {
                Err(SecretsError::KeyNotReplaceable)
            }

            fn pending(&self, _: StoreId) -> Result<Option<ProtectionKey>, SecretsError> {
                Ok(None)
            }

            fn promote(&self, _: StoreId) -> Result<(), SecretsError> {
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
    /// Key files that `WhisperCMS` makes.
    Standard(StandardKeys),
    /// The operator's key file.
    File(FileKey),
    /// The `WHISPER_SECRETS_KEY` variable.
    Environment(EnvironmentKey),
}

impl KeySource for AnyKeySource {
    fn key(&self, store: Option<StoreId>) -> Result<ProtectionKey, SecretsError> {
        match self {
            Self::Standard(source) => source.key(store),
            Self::File(source) => source.key(store),
            Self::Environment(source) => source.key(store),
        }
    }

    fn create(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        match self {
            Self::Standard(source) => source.create(store),
            Self::File(source) => source.create(store),
            Self::Environment(source) => source.create(store),
        }
    }

    fn stage(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        match self {
            Self::Standard(source) => source.stage(store),
            Self::File(source) => source.stage(store),
            Self::Environment(source) => source.stage(store),
        }
    }

    fn pending(&self, store: StoreId) -> Result<Option<ProtectionKey>, SecretsError> {
        match self {
            Self::Standard(source) => source.pending(store),
            Self::File(source) => source.pending(store),
            Self::Environment(source) => source.pending(store),
        }
    }

    fn promote(&self, store: StoreId) -> Result<(), SecretsError> {
        match self {
            Self::Standard(source) => source.promote(store),
            Self::File(source) => source.promote(store),
            Self::Environment(source) => source.promote(store),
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

/// Writes a new random key to a new file at `path`, as 64 hexadecimal characters and a newline, readable and
/// writable by its owner only, and returns the key.
///
/// # Errors
///
/// [`NewKeyError::Exists`] when a file is already at `path`, and [`NewKeyError::Io`] when it
/// cannot be written.
pub fn write_new_key(path: &Path) -> Result<ProtectionKey, NewKeyError> {
    write_key(&Privacy::default(), path).map_err(|error| {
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

/// Writes a new random key to a new file at `path`, and returns it once it is on the disk.
fn write_key(privacy: &Privacy, path: &Path) -> io::Result<ProtectionKey> {
    let key = generate_key();
    let text = key.to_hex();
    privacy
        .create(path)
        .and_then(|mut file| {
            // The key's text goes only to the new key file, which only its owner may read.
            file.write_all(text.expose().as_bytes())
                .and_then(|()| file.write_all(b"\n"))
                .and_then(|()| file.sync_all())
        })
        .map(|()| key)
}
