//! The ports of the secrets store.

use domain::secrets::{KeyCheck, ProtectionKey, Secrets, StoreId};

use super::SecretsError;

/// A protection key that was asked for, and where it was made, if it was made now.
#[derive(Debug)]
pub struct NewKey {
    /// The key.
    pub key: ProtectionKey,
    /// Where it is kept, for people; only when it was made now.
    pub place: Option<String>,
}

/// Where the protection keys of stores are: in files that `WhisperCMS` makes, or where the operator keeps
/// one (specs/088-one-key-file/contracts/library-api.md). A key belongs to the store of one ID. It is
/// changed in two phases, so that a crash never leaves a store that no kept key opens.
pub trait KeySource {
    /// The current key of `store`; `None` is a store of an early version, which has no ID. Never makes one.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`], naming the place, when there is none or it cannot be read;
    /// [`SecretsError::KeyInvalid`] when its text is not a key; and [`SecretsError::KeyFileExposed`] or
    /// [`SecretsError::KeyFileForeign`] for a key file that others can read or that is another user's.
    fn key(&self, store: Option<StoreId>) -> Result<ProtectionKey, SecretsError>;

    /// A key for the new store `store`: a new random one that is kept first, or the operator's own. Never
    /// replaces anything.
    ///
    /// # Errors
    ///
    /// Those of [`KeySource::key`], and [`SecretsError::KeyUnavailable`] when a new key cannot be kept.
    fn create(&self, store: StoreId) -> Result<NewKey, SecretsError>;

    /// Makes a new random key for `store` and keeps it as the pending one, beside the current one. The place
    /// is where it will be as the current one. A pending key that is there already is replaced.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyNotReplaceable`] when the operator keeps the key, and
    /// [`SecretsError::KeyUnavailable`] when the new one cannot be kept.
    fn stage(&self, store: StoreId) -> Result<NewKey, SecretsError>;

    /// The pending key of `store`, if a change was begun and not finished.
    ///
    /// # Errors
    ///
    /// Those of [`KeySource::key`].
    fn pending(&self, store: StoreId) -> Result<Option<ProtectionKey>, SecretsError>;

    /// Makes the pending key of `store` the current one, in one step. Does nothing when none is pending.
    ///
    /// # Errors
    ///
    /// [`SecretsError::KeyUnavailable`] when the keys cannot be changed.
    fn promote(&self, store: StoreId) -> Result<(), SecretsError>;
}

/// What is known of a store without its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreHead {
    /// Its permanent ID; `None` for a store of an early version, until its next change.
    pub id: Option<StoreId>,
    /// The check of the key that it is sealed with.
    pub check: KeyCheck,
}

/// The encrypted store of an instance's secrets. It is replaced as a whole, in one step, and only by who holds
/// its lock, so no change is lost and no two keys are made for it.
pub trait SecretsStore {
    /// Held while the store or its key changes; let go when dropped.
    type Lock;

    /// Waits until nobody else holds the lock, and takes it.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Io`] when it cannot be taken, such as in a folder that may only be read.
    fn lock(&self) -> Result<Self::Lock, SecretsError>;

    /// A new random ID, for a store that is made now.
    fn new_id(&self) -> StoreId;

    /// What is known of the store without a key, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Damaged`], [`SecretsError::UnsupportedVersion`], or [`SecretsError::Io`].
    fn head(&self) -> Result<Option<StoreHead>, SecretsError>;

    /// The secrets, or an empty set when there is no store.
    ///
    /// # Errors
    ///
    /// [`SecretsError::WrongKey`], [`SecretsError::Damaged`], [`SecretsError::UnsupportedVersion`], or
    /// [`SecretsError::Io`]; nothing is returned unless the whole store is authentic.
    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError>;

    /// Replaces the store with `secrets` sealed with `key`, under the name `id`. `lock` shows that the caller
    /// holds the store's lock.
    ///
    /// # Errors
    ///
    /// [`SecretsError::Io`] when it cannot be written; the store is then as before, or as it should be.
    fn save(
        &self,
        lock: &Self::Lock,
        id: StoreId,
        key: &ProtectionKey,
        secrets: &Secrets,
    ) -> Result<(), SecretsError>;
}
