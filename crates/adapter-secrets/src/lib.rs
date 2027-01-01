//! The secrets adapter of WhisperCMS: the encrypted secrets store and the sources of its
//! protection key (specs/006-secrets-store).
//!
//! [`FileSecretsStore`] implements the `SecretsStore` port and [`AnyKeySource`] the `KeySource`
//! port; [`PemFiles`] reads the files of a certificate. Only binaries may depend on this crate: the dependency-graph guardrail forbids any other
//! adapter, such as a future extension host, from reaching it (FR-016).

mod format;
mod keys;
mod pem;
mod store;

pub use format::{HEADER, MAX_FILE, VERSION};
pub use keys::{
    AnyKeySource, EnvironmentKey, FileKey, KEY_VARIABLE, NewKeyError, Privacy, Rights,
    StandardKeys, generate_key, unix_rights, windows_rights, write_new_key,
};
pub use pem::PemFiles;
pub use store::{DIRECTORY, FileSecretsStore, Interruption, STORE_FILE, StoreLock};
