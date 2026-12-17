//! The conformance suite of the `SecretsStore` port.

use application::secrets::{SecretsError, SecretsStore};
use domain::configuration::EnvironmentName;
use domain::secrets::{ProtectionKey, SecretName, SecretValue, Secrets};
use jiff::Timestamp;

use super::verdict;

/// One change the suite makes through [`SecretsStore::update`].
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

/// Applies `change` to `store` with [`SecretsStore::update`], opening with `key` and sealing with
/// `seal_with`. Every update a test makes through this one function shares one instantiation of
/// `update`, which is how its coverage is measured.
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
    store.update(key, seal_with, |secrets| change.apply(secrets))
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

/// Checks an empty `store` through the port only: no store exists at first, any key passes the
/// key check, and loading gives an empty set; an update creates it, sealed with its key; another
/// key fails the key check and is refused as `WrongKey`, for loads and updates alike; a failing
/// change writes nothing; and sealing with a new key keeps every secret and makes the old key
/// wrong.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(store: &impl SecretsStore) -> Result<(), String> {
    let first = ProtectionKey::from_bytes([11; 32]);
    let second = ProtectionKey::from_bytes([22; 32]);
    let empty = matches!(store.exists(), Ok(false))
        && matches!(store.check_key(&second), Ok(true))
        && loaded(store, &first) == Ok(Vec::new());
    let token = Change::Set {
        environment: "production",
        name: "git.remote.token",
        value: b"t0ken",
        seconds: 10,
    };
    let created = apply(store, &first, &first, token).is_ok()
        && matches!(store.exists(), Ok(true))
        && loaded(store, &first)
            == Ok(vec![(
                "production".to_owned(),
                "git.remote.token".to_owned(),
                b"t0ken".to_vec(),
            )]);
    let checked = matches!(store.check_key(&first), Ok(true))
        && matches!(store.check_key(&second), Ok(false));
    let wrong = loaded(store, &second) == Err(SecretsError::WrongKey)
        && apply(store, &second, &second, Change::Nothing) == Err(SecretsError::WrongKey);
    let before = loaded(store, &first);
    let failed = apply(store, &first, &first, Change::SetThenFail).is_err()
        && loaded(store, &first) == before;
    let resealed = apply(store, &first, &second, Change::Nothing).is_ok()
        && loaded(store, &second) == before
        && loaded(store, &first) == Err(SecretsError::WrongKey);
    verdict(
        "SecretsStore",
        [
            (
                empty,
                "before any write no store may exist, any key must pass, and loading must give \
                 an empty set",
            ),
            (
                created,
                "an update must create the store with the change applied",
            ),
            (
                checked,
                "check_key must accept the sealing key and refuse another",
            ),
            (
                wrong,
                "another key must be refused as WrongKey by load and update",
            ),
            (failed, "a failing change must write nothing"),
            (
                resealed,
                "sealing with a new key must keep every secret and make the old key wrong",
            ),
        ],
    )
}
