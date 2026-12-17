//! The Keychain of macOS, iOS, and iPadOS: generic passwords (research R6).

use application::secrets::SecretsError;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

/// The store's name, for messages.
pub const NAME: &str = "the Keychain";

/// `errSecItemNotFound`: no such item.
const NOT_FOUND: i32 = -25_300;

/// What `result` means for an item that may be missing: `None` when it is, else the error. The
/// error is built whenever there is one, so a missing item takes the same path as a failure.
fn found<T>(result: Result<T, security_framework::base::Error>) -> Result<Option<T>, SecretsError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            let missing = error.code() == NOT_FOUND;
            let unavailable = SecretsError::KeyUnavailable {
                reason: format!("{NAME}: {error}"),
            };
            missing.then_some(None).ok_or(unavailable)
        }
    }
}

/// The secret saved as `account` of `service`, if any.
pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>, SecretsError> {
    found(get_generic_password(service, account))
}

/// Saves `secret` as `account` of `service`, replacing what was there.
pub fn write(service: &str, account: &str, secret: &[u8]) -> Result<(), SecretsError> {
    found(set_generic_password(service, account, secret)).map(drop)
}

/// Removes `account` of `service`; nothing to remove is not an error.
pub fn delete(service: &str, account: &str) -> Result<(), SecretsError> {
    found(delete_generic_password(service, account)).map(drop)
}
