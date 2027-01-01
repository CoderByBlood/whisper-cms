//! Runs the `SecretsStore` and `KeySource` conformance suites against the fakes, and against
//! implementations that break the contracts, which the suites must reject.

use application::secrets::{KeySource, NewKey, SecretsError, SecretsStore, StoreHead};
use domain::secrets::{ProtectionKey, Secrets, StoreId};
use testkit::conformance::{key_source, secrets_store};
use testkit::fakes::{FakeKeySource, FakeSecretsStore, KeyStep};

const STORE: StoreId = StoreId::from_bytes([1; 16]);

#[test]
fn the_fake_store_conforms() {
    secrets_store::check(&FakeSecretsStore::default()).unwrap();
}

#[test]
fn the_fake_source_that_makes_keys_conforms() {
    key_source::check_making(&FakeKeySource::making()).unwrap();
}

#[test]
fn the_fake_supplied_key_source_conforms() {
    key_source::check_supplied(&FakeKeySource::supplied([5; 32])).unwrap();
}

/// A store that keeps nothing, and whose lock holds nobody back.
struct Forgetful;

impl SecretsStore for Forgetful {
    type Lock = ();

    fn lock(&self) -> Result<(), SecretsError> {
        Ok(())
    }

    fn new_id(&self) -> StoreId {
        STORE
    }

    fn head(&self) -> Result<Option<StoreHead>, SecretsError> {
        Ok(None)
    }

    fn load(&self, _: &ProtectionKey) -> Result<Secrets, SecretsError> {
        Ok(Secrets::default())
    }

    fn save(
        &self,
        (): &(),
        _: StoreId,
        _: &ProtectionKey,
        _: &Secrets,
    ) -> Result<(), SecretsError> {
        Ok(())
    }
}

#[test]
fn a_store_that_keeps_nothing_is_rejected() {
    let error = secrets_store::check(&Forgetful).unwrap_err();
    for part in [
        "save must create the store",
        "each new ID must be another one",
        "only one at a time may hold the lock",
    ] {
        assert!(error.contains(part), "{error}");
    }
}

/// A key source that never has a key.
struct Keyless;

fn unavailable() -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: "none".to_owned(),
    }
}

impl KeySource for Keyless {
    fn key(&self, _: Option<StoreId>) -> Result<ProtectionKey, SecretsError> {
        Err(unavailable())
    }

    fn create(&self, _: StoreId) -> Result<NewKey, SecretsError> {
        Err(unavailable())
    }

    fn stage(&self, _: StoreId) -> Result<NewKey, SecretsError> {
        Err(unavailable())
    }

    fn pending(&self, _: StoreId) -> Result<Option<ProtectionKey>, SecretsError> {
        Err(unavailable())
    }

    fn promote(&self, _: StoreId) -> Result<(), SecretsError> {
        Err(unavailable())
    }
}

#[test]
fn a_key_source_without_keys_is_rejected() {
    let error = key_source::check_making(&Keyless).unwrap_err();
    assert!(error.contains("create must make a key"), "{error}");
    let error = key_source::check_supplied(&Keyless).unwrap_err();
    assert!(error.contains("must return the supplied key"), "{error}");
}

#[test]
fn a_source_that_makes_keys_is_not_a_supplied_one_and_back() {
    let error = key_source::check_supplied(&FakeKeySource::making()).unwrap_err();
    assert!(error.contains("KeyNotReplaceable"), "{error}");
    let error = key_source::check_making(&FakeKeySource::supplied([5; 32])).unwrap_err();
    assert!(error.contains("stage must make a new key"), "{error}");
}

#[test]
fn the_fake_store_can_fail_and_counts_its_writes() {
    let store = FakeSecretsStore::default();
    let key = ProtectionKey::from_bytes([1; 32]);
    let apply = || secrets_store::apply(&store, &key, &key, secrets_store::Change::Nothing);
    store.forget_id();
    for fail in [
        FakeSecretsStore::set_fail_writes,
        FakeSecretsStore::set_fail_reads,
        FakeSecretsStore::set_fail_locks,
    ] {
        fail(&store, true);
        let failed = apply();
        assert!(matches!(failed, Err(SecretsError::Io { .. })), "{failed:?}");
        fail(&store, false);
    }
    assert_eq!(store.writes(), 0);
    apply().unwrap();
    assert_eq!(store.writes(), 1);
    store.forget_id();
    assert_eq!(store.head().unwrap().and_then(|head| head.id), None);
}

#[test]
fn the_fake_key_source_can_be_set_up_and_made_to_fail() {
    let keys = FakeKeySource::making();
    for step in [KeyStep::Create, KeyStep::Stage, KeyStep::Promote] {
        keys.set_failing(Some(step));
        let failed = [
            keys.create(STORE).is_err(),
            keys.stage(STORE).is_err(),
            keys.promote(STORE).is_err(),
        ];
        assert_eq!(
            failed.iter().filter(|failed| **failed).count(),
            1,
            "{step:?}"
        );
    }
    keys.set_failing(None);
    keys.set_current(Some([3; 32]));
    keys.set_pending(Some([4; 32]));
    assert_eq!(keys.current(), Some([3; 32]));
    assert_eq!(keys.pending_bytes(), Some([4; 32]));
    keys.set_unavailable(true);
    for failed in [
        keys.key(Some(STORE)).err(),
        keys.create(STORE).err(),
        keys.stage(STORE).err(),
        keys.pending(STORE).err(),
        keys.promote(STORE).err(),
    ] {
        assert!(matches!(failed, Some(SecretsError::KeyUnavailable { .. })));
    }
    keys.set_unavailable(false);
    keys.promote(STORE).unwrap();
    assert_eq!(keys.current(), Some([4; 32]));
}
