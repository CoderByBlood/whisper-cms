//! The secrets adapter of WhisperCMS: the encrypted secrets store and the sources of its
//! protection key (specs/006-secrets-store).
//!
//! [`FileSecretsStore`] implements the `SecretsStore` port and [`AnyKeySource`] the `KeySource`
//! port. Only binaries may depend on this crate: the dependency-graph guardrail forbids any other
//! adapter, such as a future extension host, from reaching it (FR-016).

mod format;
mod keys;
mod store;

pub use format::{HEADER, MAX_FILE, VERSION};
pub use keys::{
    AnyKeySource, EnvironmentKey, FileKey, KEY_VARIABLE, NewKeyError, PlatformKeys, SERVICE,
    generate_key, write_new_key,
};
pub use store::{DIRECTORY, FileSecretsStore, Interruption, STORE_FILE};
