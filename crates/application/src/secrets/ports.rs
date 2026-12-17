//! The ports of the secrets store.

use domain::secrets::{ProtectionKey, Secrets};

use super::SecretsError;

/// Where the protection key lives: the platform's credential store, a key file, or an environment
/// variable (research R5). A re-key on the platform store runs in two phases, so a crash never
/// leaves a store that no saved key opens (data-model.md "Re-key").
pub trait KeySource {
    /// The current key. Never creates one.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`] when there is none or it cannot be reached,
    /// [`SecretsError::KeyInvalid`] when its text is not a key, and
    /// [`SecretsError::KeyFileExposed`] for a key file others can read.
    fn key(&self) -> Result<ProtectionKey, SecretsError>;

    /// The current key, creating and saving a new random one if none is saved. Only the platform
    /// source creates keys; the others behave as [`KeySource::key`].
    ///
    /// # Errors
    ///
    /// As [`KeySource::key`], and [`SecretsError::KeyUnavailable`] when a new key cannot be saved.
    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError>;

    /// Generates a new random key and saves it as the pending key, beside the current one, then
    /// returns it.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyNotReplaceable`] for a file or variable source, whose new key the
    /// operator supplies, and [`SecretsError::KeyUnavailable`] when it cannot be saved.
    fn stage_new(&self) -> Result<ProtectionKey, SecretsError>;

    /// The pending key, if a re-key was started and not finished.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`] when the store holding it cannot be reached.
    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError>;

    /// Makes the pending key current and removes the pending entry. Does nothing when there is no
    /// pending key.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`] when the store holding it cannot be reached.
    fn promote(&self) -> Result<(), SecretsError>;
}

/// The encrypted store of an instance's secrets. Every change is all or nothing, and changes are
/// serialized, so none is lost (research R3).
pub trait SecretsStore {
    /// Whether a store exists.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Io`] when that cannot be found out.
    fn exists(&self) -> Result<bool, SecretsError>;

    /// Whether `key` is the key the store is sealed with, judged by the store's key check alone;
    /// `true` when no store exists.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Damaged`], [`SecretsError::UnsupportedVersion`], or [`SecretsError::Io`]
    /// when the store's header cannot be read.
    fn check_key(&self, key: &ProtectionKey) -> Result<bool, SecretsError>;

    /// The secrets, or an empty set when no store exists.
    ///
    /// # Errors
    ///
    /// [`SecretsError::WrongKey`], [`SecretsError::Damaged`],
    /// [`SecretsError::UnsupportedVersion`], or [`SecretsError::Io`]; nothing is returned unless
    /// the whole store is authentic.
    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError>;

    /// Opens the store with `key` (or starts from an empty set when none exists), applies
    /// `change`, and seals the result with `seal_with`, all under an exclusive lock, replacing the
    /// store atomically. When `change` fails, nothing is written. Returns `change`'s output.
    ///
    /// # Errors
    ///
    /// The errors of [`SecretsStore::load`], `change`'s error, or [`SecretsError::Io`] when the
    /// new store cannot be written; the old store is then unchanged.
    fn update<T>(
        &self,
        key: &ProtectionKey,
        seal_with: &ProtectionKey,
        change: impl FnOnce(&mut Secrets) -> Result<T, SecretsError>,
    ) -> Result<T, SecretsError>;
}
