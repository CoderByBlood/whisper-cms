//! The conformance suite of the `SecretsStore` port.

use std::sync::mpsc;
use std::time::Duration;

use application::secrets::{SecretsError, SecretsStore, StoreHead};
use domain::configuration::EnvironmentName;
use domain::secrets::{ProtectionKey, SecretName, SecretValue, Secrets, StoreId};
use jiff::Timestamp;

use super::verdict;

/// One change the suite makes with [`apply`].
#[derive(Clone, Copy, Debug)]
pub enum Change<'a> {
    /// Sets `name` to `value` in `environment` at `seconds` since the epoch.
    Set {
        /// The environment.
        environment: &'a str,
        /// The secret.
        name: &'a str,
        /// The value.
        value: &'a [u8],
        /// When it is set.
        seconds: i64,
    },
    /// Sets a secret, then fails, so nothing must be written.
    SetThenFail,
    /// Changes nothing, as a re-key does.
    Nothing,
}

impl Change<'_> {
    /// Applies the change to `secrets`.
    fn apply(self, secrets: &mut Secrets) -> Result<(), SecretsError> {
        match self {
            Self::Set {
                environment,
                name,
                value,
                seconds,
            } => set(secrets, environment, name, value, seconds),
            Self::SetThenFail => set(secrets, "production", "never.stored", b"x", 0)
                .and(Err(SecretsError::Full { max: Secrets::MAX })),
            Self::Nothing => Ok(()),
        }
    }
}

/// Sets one secret. Bad test input, or a full set, fails as [`SecretsError::Full`].
fn set(
    secrets: &mut Secrets,
    environment: &str,
    name: &str,
    value: &[u8],
    seconds: i64,
) -> Result<(), SecretsError> {
    let refused = SecretsError::Full { max: Secrets::MAX };
    EnvironmentName::new(environment)
        .ok()
        .zip(SecretName::new(name).ok())
        .zip(SecretValue::new(value.to_vec()).ok())
        .and_then(|((environment, name), value)| {
            let changed = Timestamp::from_second(seconds).unwrap_or(Timestamp::UNIX_EPOCH);
            secrets.set(environment, name, value, changed).ok()
        })
        .ok_or(refused)
}

/// Opens `store` with `key` under its lock, applies `change`, and seals it with `seal_with`. A store that there
/// is keeps its ID; one that is new, or has none yet, gets a new one.
///
/// # Errors
///
/// The store's error or the change's.
pub fn apply(
    store: &impl SecretsStore,
    key: &ProtectionKey,
    seal_with: &ProtectionKey,
    change: Change<'_>,
) -> Result<(), SecretsError> {
    store.lock().and_then(|lock| {
        store
            .load(key)
            .and_then(|mut secrets| change.apply(&mut secrets).map(|()| secrets))
            .and_then(|secrets| store.head().map(|head| (head, secrets)))
            .and_then(|(head, secrets)| {
                let id = head.and_then(|head| head.id);
                let id = id.unwrap_or_else(|| store.new_id());
                store.save(&lock, id, seal_with, &secrets)
            })
    })
}

/// The environment, name, and value of every secret in `secrets`, in record order.
fn contents(secrets: &Secrets) -> Vec<(String, String, Vec<u8>)> {
    secrets
        .entries()
        .map(|(record, value)| {
            (
                record.environment.to_string(),
                record.name.to_string(),
                value.expose().to_vec(),
            )
        })
        .collect()
}

/// What loading with `key` gives: the contents, or the error.
fn loaded(
    store: &impl SecretsStore,
    key: &ProtectionKey,
) -> Result<Vec<(String, String, Vec<u8>)>, SecretsError> {
    store.load(key).map(|secrets| contents(&secrets))
}

/// What is known of the store without a key: its ID, and whether its check is that of `key`.
fn known(
    store: &impl SecretsStore,
    key: &ProtectionKey,
) -> Result<Option<(Option<StoreId>, bool)>, SecretsError> {
    let about = |head: StoreHead| (head.id, head.check.matches(key));
    store.head().map(|head| head.map(about))
}

/// Whether a second lock is given only once the first is let go.
fn excludes(store: &(impl SecretsStore + Sync)) -> bool {
    let (sender, receiver) = mpsc::channel();
    store.lock().is_ok_and(|first| {
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let second = store.lock();
                let _ = sender.send(second.is_ok());
            });
            let waits = receiver.recv_timeout(Duration::from_millis(50)).is_err();
            drop(first);
            waits && receiver.recv() == Ok(true)
        })
    })
}

/// Checks an empty `store` through the port only: nothing is known of it at first, and loading gives an empty
/// set; `save` makes it, under its ID and sealed with its key, and another key is refused as `WrongKey`; the ID
/// stays when the key changes, every secret too, and the old key is wrong; a change that fails writes nothing;
/// each new ID is another one; and only one at a time holds the lock.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(store: &(impl SecretsStore + Sync)) -> Result<(), String> {
    let first = ProtectionKey::from_bytes([11; 32]);
    let second = ProtectionKey::from_bytes([22; 32]);
    let empty = known(store, &first) == Ok(None) && loaded(store, &first) == Ok(Vec::new());
    let token = Change::Set {
        environment: "production",
        name: "git.remote.token",
        value: b"t0ken",
        seconds: 10,
    };
    let created = apply(store, &first, &first, token).is_ok()
        && loaded(store, &first)
            == Ok(vec![(
                "production".to_owned(),
                "git.remote.token".to_owned(),
                b"t0ken".to_vec(),
            )]);
    let head = known(store, &first);
    let named = matches!(head, Ok(Some((Some(_), true))))
        && matches!(known(store, &second), Ok(Some((_, false))));
    let wrong = loaded(store, &second) == Err(SecretsError::WrongKey);
    let before = loaded(store, &first);
    let failed = apply(store, &first, &first, Change::SetThenFail).is_err()
        && loaded(store, &first) == before;
    let resealed = apply(store, &first, &second, Change::Nothing).is_ok()
        && loaded(store, &second) == before
        && loaded(store, &first) == Err(SecretsError::WrongKey)
        && known(store, &second) == head;
    let ids = store.new_id() != store.new_id();
    verdict(
        "SecretsStore",
        [
            (
                empty,
                "before any write nothing may be known, and loading must give an empty set",
            ),
            (created, "save must create the store with its secrets"),
            (
                named,
                "head must give the ID and the check of the sealing key",
            ),
            (wrong, "another key must be refused as WrongKey"),
            (failed, "a failing change must write nothing"),
            (
                resealed,
                "sealing with a new key must keep the ID and every secret, and make the old key wrong",
            ),
            (ids, "each new ID must be another one"),
            (excludes(store), "only one at a time may hold the lock"),
        ],
    )
}
