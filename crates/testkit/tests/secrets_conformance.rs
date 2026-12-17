//! Runs the `SecretsStore` and `KeySource` conformance suites against the fakes, and against
//! implementations that break the contracts, which the suites must reject.

use application::secrets::{KeySource, SecretsError, SecretsStore};
use domain::secrets::{ProtectionKey, Secrets};
use testkit::conformance::{key_source, secrets_store};
use testkit::fakes::{FakeKeySource, FakeSecretsStore};

#[test]
fn the_fake_store_conforms() {
    secrets_store::check(&FakeSecretsStore::default()).unwrap();
}

#[test]
fn the_fake_platform_key_source_conforms() {
    key_source::check_platform(&FakeKeySource::platform()).unwrap();
}

#[test]
fn the_fake_supplied_key_source_conforms() {
    key_source::check_supplied(&FakeKeySource::supplied([5; 32])).unwrap();
}

/// A store that keeps nothing.
struct Forgetful;

impl SecretsStore for Forgetful {
    fn exists(&self) -> Result<bool, SecretsError> {
        Ok(false)
    }

    fn check_key(&self, _: &ProtectionKey) -> Result<bool, SecretsError> {
        Ok(true)
    }

    fn load(&self, _: &ProtectionKey) -> Result<Secrets, SecretsError> {
        Ok(Secrets::default())
    }

    fn update<T>(
        &self,
        _: &ProtectionKey,
        _: &ProtectionKey,
        change: impl FnOnce(&mut Secrets) -> Result<T, SecretsError>,
    ) -> Result<T, SecretsError> {
        change(&mut Secrets::default())
    }
}

#[test]
fn a_store_that_keeps_nothing_is_rejected() {
    let error = secrets_store::check(&Forgetful).unwrap_err();
    assert!(error.contains("an update must create the store"), "{error}");
}

/// A key source that never has a key.
struct Keyless;

fn unavailable() -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: "none".to_owned(),
    }
}

impl KeySource for Keyless {
    fn key(&self) -> Result<ProtectionKey, SecretsError> {
        Err(unavailable())
    }

    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError> {
        Err(unavailable())
    }

    fn stage_new(&self) -> Result<ProtectionKey, SecretsError> {
        Err(unavailable())
    }

    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError> {
        Err(unavailable())
    }

    fn promote(&self) -> Result<(), SecretsError> {
        Err(unavailable())
    }
}

#[test]
fn a_key_source_without_keys_is_rejected() {
    let error = key_source::check_platform(&Keyless).unwrap_err();
    assert!(
        error.contains("key_or_create must create one key"),
        "{error}"
    );
    let error = key_source::check_supplied(&Keyless).unwrap_err();
    assert!(error.contains("must return the supplied key"), "{error}");
}

#[test]
fn a_platform_source_is_not_a_supplied_one_and_back() {
    let error = key_source::check_supplied(&FakeKeySource::platform()).unwrap_err();
    assert!(error.contains("KeyNotReplaceable"), "{error}");
    let error = key_source::check_platform(&FakeKeySource::supplied([5; 32])).unwrap_err();
    assert!(error.contains("stage_new must return a new key"), "{error}");
}

#[test]
fn the_fake_store_can_fail_writes_and_counts_them() {
    let store = FakeSecretsStore::default();
    let key = ProtectionKey::from_bytes([1; 32]);
    store.set_fail_writes(true);
    let failed = secrets_store::apply(&store, &key, &key, secrets_store::Change::Nothing);
    assert!(matches!(failed, Err(SecretsError::Io { .. })), "{failed:?}");
    assert_eq!(store.writes(), 0);
    store.set_fail_writes(false);
    secrets_store::apply(&store, &key, &key, secrets_store::Change::Nothing).unwrap();
    assert_eq!(store.writes(), 1);
}

#[test]
fn the_fake_key_source_can_be_set_up_and_made_unavailable() {
    let keys = FakeKeySource::platform();
    assert!(matches!(
        keys.key(),
        Err(SecretsError::KeyUnavailable { .. })
    ));
    keys.set_current(Some([3; 32]));
    keys.set_pending(Some([4; 32]));
    assert_eq!(keys.current(), Some([3; 32]));
    assert_eq!(keys.pending_bytes(), Some([4; 32]));
    keys.set_unavailable(true);
    for failed in [
        keys.key().err(),
        keys.key_or_create().err(),
        keys.stage_new().err(),
        keys.pending().err(),
        keys.promote().err(),
    ] {
        assert!(matches!(failed, Some(SecretsError::KeyUnavailable { .. })));
    }
    keys.set_unavailable(false);
    keys.promote().unwrap();
    assert_eq!(keys.current(), Some([4; 32]));
}
