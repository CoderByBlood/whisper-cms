//! The in-memory fake of the `SecretsStore` port.

use std::sync::{Mutex, PoisonError};

use application::secrets::{SecretsError, SecretsStore};
use domain::configuration::EnvironmentName;
use domain::secrets::{KeyCheck, ProtectionKey, SecretName, SecretValue, Secrets};
use jiff::Timestamp;

/// One stored secret, as the fake keeps it.
type Stored = (EnvironmentName, SecretName, Vec<u8>, Timestamp);

/// What a sealed store holds: the check of the key it is sealed with, and its secrets.
#[derive(Debug)]
struct Sealed {
    check: KeyCheck,
    secrets: Vec<Stored>,
}

/// A secrets store in memory. It keeps the check of the key it was sealed with, so a wrong key is
/// refused, and it can be told to fail writes, as a full disk would.
#[derive(Debug, Default)]
pub struct FakeSecretsStore {
    sealed: Mutex<Option<Sealed>>,
    /// After how many writes they fail.
    fail_from: Mutex<Option<usize>>,
    writes: Mutex<usize>,
}

impl FakeSecretsStore {
    /// Makes every later write fail with [`SecretsError::Io`], or succeed again.
    pub fn set_fail_writes(&self, fail: bool) {
        *self
            .fail_from
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = fail.then_some(0);
    }

    /// Makes writes fail once `more` of them have succeeded.
    pub fn fail_writes_after(&self, more: usize) {
        let from = self.writes().saturating_add(more);
        *self
            .fail_from
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(from);
    }

    /// How many times the store was written.
    #[must_use]
    pub fn writes(&self) -> usize {
        *self.writes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens the store with `key`; an empty set when there is none.
    fn open(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError> {
        let sealed = self.sealed.lock().unwrap_or_else(PoisonError::into_inner);
        match sealed.as_ref() {
            None => Ok(Secrets::default()),
            Some(sealed) if !sealed.check.matches(key) => Err(SecretsError::WrongKey),
            Some(sealed) => Ok(rebuild(&sealed.secrets)),
        }
    }

    /// Replaces the store with `secrets` sealed with `key`.
    fn seal(&self, secrets: &Secrets, key: &ProtectionKey) -> Result<(), SecretsError> {
        let fail_from = *self
            .fail_from
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if fail_from.is_some_and(|from| self.writes() >= from) {
            return Err(SecretsError::Io {
                path: "fake-secrets-store".into(),
                reason: "the fake store was told to fail writes".to_owned(),
            });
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
        *self.sealed.lock().unwrap_or_else(PoisonError::into_inner) = Some(Sealed {
            check: key.check(),
            secrets: stored,
        });
        *self.writes.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Ok(())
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
    fn exists(&self) -> Result<bool, SecretsError> {
        Ok(self
            .sealed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some())
    }

    fn check_key(&self, key: &ProtectionKey) -> Result<bool, SecretsError> {
        Ok(self
            .sealed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(|sealed| sealed.check.matches(key)))
    }

    fn load(&self, key: &ProtectionKey) -> Result<Secrets, SecretsError> {
        self.open(key)
    }

    fn update<T>(
        &self,
        key: &ProtectionKey,
        seal_with: &ProtectionKey,
        change: impl FnOnce(&mut Secrets) -> Result<T, SecretsError>,
    ) -> Result<T, SecretsError> {
        // Written without branches of its own, so the success path covers it whatever `T` is.
        self.open(key).and_then(|mut secrets| {
            change(&mut secrets).and_then(|output| self.seal(&secrets, seal_with).map(|()| output))
        })
    }
}
