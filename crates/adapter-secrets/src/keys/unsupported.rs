//! Platforms without a credential store WhisperCMS can use yet: Android until the admin client of
//! feature 41 brings the app context its keystore needs (TD-16). A key file works meanwhile.

use application::secrets::SecretsError;

/// The store's name, for messages.
pub const NAME: &str = "the platform credential store";

/// Why there is no store.
fn none() -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: "this platform has no credential store WhisperCMS can use yet; set \
                 `secrets.key = \"file\"`"
            .to_owned(),
    }
}

/// Always fails: there is no store.
pub fn read(_: &str, _: &str) -> Result<Option<Vec<u8>>, SecretsError> {
    Err(none())
}

/// Always fails: there is no store.
pub fn write(_: &str, _: &str, _: &[u8]) -> Result<(), SecretsError> {
    Err(none())
}

/// Always fails: there is no store.
pub fn delete(_: &str, _: &str) -> Result<(), SecretsError> {
    Err(none())
}
