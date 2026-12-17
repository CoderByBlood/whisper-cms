//! Windows Credential Manager, through an explicit `keyring-core` store; never the global default
//! store (research R6, Principle XI).

use application::secrets::SecretsError;
use keyring_core::api::CredentialStoreApi;
use keyring_core::{Entry, Error};
use windows_native_keyring_store::Store;

/// The store's name, for messages.
pub const NAME: &str = "Windows Credential Manager";

/// What `result` means for an entry that may be missing: `None` when it is, else the error. The
/// error is built whenever there is one, so a missing entry takes the same path as a failure.
fn found<T>(result: Result<T, Error>) -> Result<Option<T>, SecretsError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            let missing = matches!(error, Error::NoEntry);
            let unavailable = SecretsError::KeyUnavailable {
                reason: format!("{NAME}: {error}"),
            };
            missing.then_some(None).ok_or(unavailable)
        }
    }
}

/// The entry for `account` of `service`.
fn entry(service: &str, account: &str) -> Result<Entry, Error> {
    Store::new().and_then(|store| store.build(service, account, None))
}

/// The secret saved as `account` of `service`, if any.
pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>, SecretsError> {
    found(entry(service, account).and_then(|entry| entry.get_secret()))
}

/// Saves `secret` as `account` of `service`, replacing what was there.
pub fn write(service: &str, account: &str, secret: &[u8]) -> Result<(), SecretsError> {
    found(entry(service, account).and_then(|entry| entry.set_secret(secret))).map(drop)
}

/// Removes `account` of `service`; nothing to remove is not an error.
pub fn delete(service: &str, account: &str) -> Result<(), SecretsError> {
    found(entry(service, account).and_then(|entry| entry.delete_credential())).map(drop)
}
