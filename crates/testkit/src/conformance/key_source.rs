//! The conformance suite of the `KeySource` port.

use application::secrets::{KeySource, NewKey, SecretsError};
use domain::secrets::{KeyCheck, ProtectionKey, StoreId};

use super::verdict;

/// The check of a key, so keys can be compared without exposing them.
type Checked = Result<KeyCheck, SecretsError>;

/// The check of `key`.
fn check_of(key: Result<ProtectionKey, SecretsError>) -> Checked {
    key.map(|key| key.check())
}

/// The check of the new key `new`, and where it was made.
fn made(new: Result<NewKey, SecretsError>) -> (Checked, Option<String>) {
    new.map_or_else(
        |error| (Err(error), None),
        |NewKey { key, place }| (Ok(key.check()), place),
    )
}

/// The check of the pending key of `store`.
fn pending(source: &impl KeySource, store: StoreId) -> Result<Option<KeyCheck>, SecretsError> {
    let pending = source.pending(store);
    pending.map(|pending| pending.map(|key| key.check()))
}

/// Checks a source that *makes* keys and has none yet, through the port only: `key` never makes one; `create`
/// makes one, says where, and is not done twice; each store has its own; `stage` keeps a new one as pending, also
/// twice, and changes no current one; `promote` puts it in the place of the current one, and does nothing when
/// none is pending; and a store without an ID has no key.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_making(source: &impl KeySource) -> Result<(), String> {
    let (one, other) = (StoreId::from_bytes([1; 16]), StoreId::from_bytes([2; 16]));
    let unavailable = |key: Checked| matches!(key, Err(SecretsError::KeyUnavailable { .. }));
    let none = unavailable(check_of(source.key(Some(one))))
        && unavailable(check_of(source.key(None)))
        && pending(source, one) == Ok(None);
    let (created, place) = made(source.create(one));
    let current = || check_of(source.key(Some(one)));
    let kept = created.is_ok() && current() == created && place.is_some();
    let (second, _) = made(source.create(other));
    let apart = second.is_ok() && second != created && current() == created;
    let (stale, _) = made(source.stage(one));
    let (staged, staged_place) = made(source.stage(one));
    let new_key = staged.is_ok()
        && staged != created
        && staged != stale
        && staged_place == place
        && pending(source, one) == staged.clone().map(Some);
    let unchanged = current() == created && pending(source, other) == Ok(None);
    let promoted = source.promote(one).is_ok() && current() == staged;
    let cleared = pending(source, one) == Ok(None) && check_of(source.key(Some(other))) == second;
    let idle = source.promote(one).is_ok() && current() == staged;
    verdict(
        "KeySource (making)",
        [
            (
                none,
                "before create there must be no key, and key must make none",
            ),
            (kept, "create must make a key, keep it, and say where"),
            (apart, "each store must have a key of its own"),
            (
                new_key,
                "stage must make a new key, keep it as the pending one, and say where it will be",
            ),
            (unchanged, "stage must not change a current key"),
            (promoted, "promote must make the pending key current"),
            (cleared, "after promote there must be no pending key"),
            (idle, "promote with no pending key must change nothing"),
        ],
    )
}

/// Checks a *supplied* source, whose key the operator gives (a key file or a variable), through the port only:
/// `key` and `create` give the same key for every store, and `create` says no place; `stage` is refused with
/// [`SecretsError::KeyNotReplaceable`]; nothing is ever pending; and `promote` does nothing.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check_supplied(source: &impl KeySource) -> Result<(), String> {
    let store = StoreId::from_bytes([1; 16]);
    let key = check_of(source.key(None));
    let same = key.is_ok()
        && check_of(source.key(Some(store))) == key
        && made(source.create(store)) == (key.clone(), None);
    let refused = made(source.stage(store)).0 == Err(SecretsError::KeyNotReplaceable);
    let none = pending(source, store) == Ok(None);
    let idle = source.promote(store).is_ok() && check_of(source.key(Some(store))) == key;
    verdict(
        "KeySource (supplied)",
        [
            (same, "key and create must return the supplied key"),
            (refused, "stage must be refused with KeyNotReplaceable"),
            (none, "a supplied source must have no pending key"),
            (idle, "promote must change nothing"),
        ],
    )
}
