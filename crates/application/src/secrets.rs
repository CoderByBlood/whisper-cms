//! The secrets store: its ports, its errors, and the use cases that add, list, remove, read, and
//! re-key secrets (Principle IX.4; specs/006-secrets-store).
//!
//! Values are read only through [`read_secret`], which names the [`TrustedReader`] asking: the one
//! reviewed list of components that may see a value (FR-012). The encrypted store and the
//! protection key are the [`SecretsStore`] and [`KeySource`] ports, which `adapter-secrets`
//! implements; no other adapter may depend on it, so an extension host can never reach a value
//! (FR-016).

mod error;
mod ports;
mod use_cases;

pub use error::SecretsError;
pub use ports::{KeySource, SecretsStore};
pub(crate) use use_cases::existing_or_new_key;
pub use use_cases::{
    NewSecret, SiteEnvironments, TrustedReader, keep_certificate, list_secrets, notice_key,
    read_secret, rekey, remove_secret, set_secret, site_environment,
};
