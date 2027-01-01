//! The in-memory fake of the `SecretsStore` port.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use application::secrets::{SecretsError, SecretsStore, StoreHead};
use domain::configuration::EnvironmentName;
use domain::secrets::{ProtectionKey, SecretName, SecretValue, Secrets, StoreId};
use jiff::Timestamp;

/// One stored secret, as the fake keeps it.
type Stored = (EnvironmentName, SecretName, Vec<u8>, Timestamp);

/// What a sealed store holds: its ID, the check of the key it is sealed with, and its secrets.
#[derive(Debug)]
struct Sealed {
    head: StoreHead,
    secrets: Vec<Stored>,
}

/// Whether somebody holds the lock, and who waits for it.
#[derive(Debug, Default)]
struct Locked {
    held: Mutex<bool>,
    free: Condvar,
}

/// The lock of a [`FakeSecretsStore`].
#[derive(Debug)]
pub struct FakeLock(Arc<Locked>);

impl Drop for FakeLock {
    fn drop(&mut self) {
        *lock(&self.0.held) = false;
        self.0.free.notify_one();
    }
}

/// What of a [`FakeSecretsStore`] a test makes fail.
#[derive(Debug, Default)]
struct Failing {
    /// After how many writes they fail.
    writes_from: Option<usize>,
    reads: bool,
    locks: bool,
}

/// A secrets store in memory. It keeps the check of the key it was sealed with, so a wrong key is refused. Its
/// IDs are `[1; 16]`, `[2; 16]`, and so on. It can be told to fail writes, as a full disk would, reads, and
/// locks, as a folder that may only be read would.
#[derive(Debug, Default)]
pub struct FakeSecretsStore {
    sealed: Mutex<Option<Sealed>>,
    locked: Arc<Locked>,
    failing: Mutex<Failing>,
    writes: Mutex<usize>,
    ids: Mutex<u8>,
}

/// The content of `mutex`, also after a panic elsewhere.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The error of what a test makes fail.
fn told(what: &str) -> SecretsError {
    SecretsError::Io {
        path: "fake-secrets-store".into(),
        reason: format!("the fake store was told to fail {what}"),
    }
}

impl FakeSecretsStore {
    /// Makes every later write fail with [`SecretsError::Io`], or succeed again.
    pub fn set_fail_writes(&self, fail: bool) {
        lock(&self.failing).writes_from = fail.then_some(0);
    }

    /// Makes writes fail once `more` of them have succeeded.
    pub fn fail_writes_after(&self, more: usize) {
        let from = self.writes().saturating_add(more);
        lock(&self.failing).writes_from = Some(from);
    }

    /// Makes every later read fail with [`SecretsError::Io`], or succeed again.
    pub fn set_fail_reads(&self, fail: bool) {
        lock(&self.failing).reads = fail;
    }

    /// Makes every later lock fail with [`SecretsError::Io`], or succeed again.
    pub fn set_fail_locks(&self, fail: bool) {
        lock(&self.failing).locks = fail;
    }

    /// Takes the store's ID away, as a store of an early version has none.
    pub fn forget_id(&self) {
        if let Some(sealed) = lock(&self.sealed).as_mut() {
            sealed.head.id = None;
        }
    }

    /// How many times the store was written.
    #[must_use]
    pub fn writes(&self) -> usize {
        *lock(&self.writes)
    }
}

/// The set `stored` describes. Everything stored came from a valid set, so every value and the
/// count are valid again.
fn rebuild(stored: &[Stored]) -> Secrets {
    stored
        .iter()
        .filter_map(|(environment, name, value, changed)| {
            SecretValue::new(value.clone())
                .ok()
                .map(|value| (environment, name, value, changed))
        })
        .fold(
            Secrets::default(),
            |mut secrets, (environment, name, value, changed)| {
                let _ = secrets.set(environment.clone(), name.clone(), value, *changed);
                secrets
            },
        )
}

impl SecretsStore for FakeSecretsStore {
    type Lock = FakeLock;

    fn lock(&self) -> Result<FakeLock, SecretsError> {
        if lock(&self.failing).locks {
            return Err(told("locks"));
        }
        let free = |held: &mut bool| *held;
        let held = self.locked.free.wait_while(lock(&self.locked.held), free);
        *held.unwrap_or_else(PoisonError::into_inner) = true;
        Ok(FakeLock(Arc::clone(&self.locked)))
    }

    fn new_id(&self) -> StoreId {
        let mut ids = lock(&self.ids);
        *ids = ids.wrapping_add(1);
        StoreId::from_bytes([*ids; 16])
    }

    fn head(&self) -> Result<Option<StoreHead>, SecretsError> {
        if lock(&self.failing).reads {
            return Err(told("reads"));
        }
        Ok(lock(&self.sealed).as_ref().map(|sealed| sealed.head))
    }

    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError> {
        match lock(&self.sealed).as_ref() {
            None => Ok(Secrets::default()),
            Some(sealed) if !sealed.head.check.matches(key) => Err(SecretsError::WrongKey),
            Some(sealed) => Ok(rebuild(&sealed.secrets)),
        }
    }

    fn save(
        &self,
        _: &FakeLock,
        id: StoreId,
        key: &ProtectionKey,
        secrets: &Secrets,
    ) -> Result<(), SecretsError> {
        let from = lock(&self.failing).writes_from;
        if from.is_some_and(|from| self.writes() >= from) {
            return Err(told("writes"));
        }
        let stored = secrets
            .entries()
            .map(|(record, value)| {
                (
                    record.environment,
                    record.name,
                    value.expose().to_vec(),
                    record.changed,
                )
            })
            .collect();
        *lock(&self.sealed) = Some(Sealed {
            head: StoreHead {
                id: Some(id),
                check: key.check(),
            },
            secrets: stored,
        });
        *lock(&self.writes) += 1;
        Ok(())
    }
}
