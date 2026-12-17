//! The conformance suite of the `KeySource` port.

use application::secrets::{KeySource, SecretsError};
use domain::secrets::{KeyCheck, ProtectionKey};

use super::verdict;

/// The check of `key`, so keys can be compared without exposing them.
fn check_of(key: Result<ProtectionKey, SecretsError>) -> Result<KeyCheck, SecretsError> {
    key.map(|key| key.check())
}

/// Checks a *platform* source, which creates keys and supports the two-phase re-key, through the
/// port only: `key_or_create` gives the same key on every call and `key` returns it; `stage_new`
/// returns a new key and makes it pending without changing the current key; `promote` makes the
/// pending key current and clears it; and `promote` with nothing pending changes nothing.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_platform(source: &impl KeySource) -> Result<(), String> {
    let created = check_of(source.key_or_create());
    let again = check_of(source.key_or_create());
    let current = check_of(source.key());
    let stable = created.is_ok() && created == again && created == current;
    let staged = check_of(source.stage_new());
    let pending = source
        .pending()
        .map(|pending| pending.map(|key| key.check()));
    let unchanged = check_of(source.key()) == created;
    let new_key = staged.is_ok() && staged != created && pending == staged.clone().map(Some);
    let promoted = source.promote().is_ok();
    let now_current = check_of(source.key()) == staged;
    let cleared = matches!(source.pending(), Ok(None));
    let idle = source.promote().is_ok() && check_of(source.key()) == staged;
    verdict(
        "KeySource (platform)",
        [
            (
                stable,
                "key_or_create must create one key and return it again, and key must return it",
            ),
            (
                new_key,
                "stage_new must return a new key and make it the pending key",
            ),
            (unchanged, "stage_new must not change the current key"),
            (
                promoted && now_current,
                "promote must make the pending key current",
            ),
            (cleared, "after promote there must be no pending key"),
            (idle, "promote with no pending key must change nothing"),
        ],
    )
}

/// Checks a *supplied* source, whose key the operator gives (a key file or a variable), through
/// the port only: `key` and `key_or_create` return the same key; `stage_new` is refused with
/// [`SecretsError::KeyNotReplaceable`]; nothing is ever pending; and `promote` does nothing.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_supplied(source: &impl KeySource) -> Result<(), String> {
    let key = check_of(source.key());
    let same = key.is_ok() && check_of(source.key_or_create()) == key;
    let refused = matches!(source.stage_new(), Err(SecretsError::KeyNotReplaceable));
    let none = matches!(source.pending(), Ok(None));
    let idle = source.promote().is_ok() && check_of(source.key()) == key;
    verdict(
        "KeySource (supplied)",
        [
            (same, "key and key_or_create must return the supplied key"),
            (refused, "stage_new must be refused with KeyNotReplaceable"),
            (none, "a supplied source must have no pending key"),
            (idle, "promote must change nothing"),
        ],
    )
}
