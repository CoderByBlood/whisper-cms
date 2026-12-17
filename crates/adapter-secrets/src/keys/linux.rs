//! The Secret Service of Linux desktops (GNOME Keyring, `KWallet`), over the session D-Bus
//! (research R6).

use std::collections::HashMap;

use application::secrets::SecretsError;
use secret_service::EncryptionType;
use secret_service::blocking::{Collection, Item, SecretService};

/// The store's name, for messages.
pub const NAME: &str = "the Secret Service";

/// The error for a Secret Service that cannot be reached or used.
fn unavailable(error: &secret_service::Error) -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: format!("{NAME}: {error}"),
    }
}

/// The attributes that identify the entry for `account` of `service`.
fn attributes<'a>(service: &'a str, account: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([
        ("application", "whispercms"),
        ("service", service),
        ("account", account),
    ])
}

/// Runs `act` on the default collection, unlocked.
fn with_collection<T>(
    act: impl FnOnce(&Collection<'_>) -> Result<T, secret_service::Error>,
) -> Result<T, SecretsError> {
    SecretService::connect(EncryptionType::Dh)
        .and_then(|service| {
            service
                .get_default_collection()
                .and_then(|collection| collection.ensure_unlocked().and_then(|()| act(&collection)))
        })
        .map_err(|error| unavailable(&error))
}

/// The secret saved as `account` of `service`, if any.
pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>, SecretsError> {
    with_collection(|collection| {
        collection
            .search_items(attributes(service, account))
            .and_then(|items| items.first().map(Item::get_secret).transpose())
    })
}

/// Saves `secret` as `account` of `service`, replacing what was there.
pub fn write(service: &str, account: &str, secret: &[u8]) -> Result<(), SecretsError> {
    with_collection(|collection| {
        collection
            .create_item(
                &format!("{service}: {account}"),
                attributes(service, account),
                secret,
                true,
                "text/plain",
            )
            .map(drop)
    })
}

/// Removes `account` of `service`; nothing to remove is not an error.
pub fn delete(service: &str, account: &str) -> Result<(), SecretsError> {
    with_collection(|collection| {
        collection
            .search_items(attributes(service, account))
            .and_then(|items| items.iter().try_for_each(Item::delete))
    })
}
