//! The in-memory fake of the `KeySource` port.

use std::sync::{Mutex, PoisonError};

use application::secrets::{KeySource, SecretsError};
use domain::secrets::ProtectionKey;

/// The keys a [`FakeKeySource`] holds.
#[derive(Debug, Default)]
struct Held {
    current: Option<[u8; 32]>,
    pending: Option<[u8; 32]>,
    generated: u8,
    unavailable: bool,
}

/// A key source in memory. A *platform* fake creates keys and supports the two-phase re-key, as
/// the platform credential store does; a *supplied* fake holds one key given to it, as a key file
/// or variable does. Generated keys are `[1; 32]`, `[2; 32]`, and so on, so tests can rebuild
/// them. It can be made unavailable, as a locked credential store is.
#[derive(Debug)]
pub struct FakeKeySource {
    platform: bool,
    held: Mutex<Held>,
}

impl FakeKeySource {
    /// A platform source with no key yet.
    #[must_use]
    pub fn platform() -> Self {
        Self {
            platform: true,
            held: Mutex::default(),
        }
    }

    /// A supplied source holding `key`, given as its bytes.
    #[must_use]
    pub fn supplied(key: [u8; 32]) -> Self {
        Self {
            platform: false,
            held: Mutex::new(Held {
                current: Some(key),
                ..Held::default()
            }),
        }
    }

    /// Makes every later call fail with [`SecretsError::KeyUnavailable`], or work again.
    pub fn set_unavailable(&self, unavailable: bool) {
        self.with(|held| held.unavailable = unavailable);
    }

    /// Replaces the current key, as an operator editing a key file would; `None` removes it.
    pub fn set_current(&self, key: Option<[u8; 32]>) {
        self.with(|held| held.current = key);
    }

    /// Sets the pending key, as an interrupted re-key leaves it.
    pub fn set_pending(&self, key: Option<[u8; 32]>) {
        self.with(|held| held.pending = key);
    }

    /// The current key's bytes, if there is one.
    #[must_use]
    pub fn current(&self) -> Option<[u8; 32]> {
        self.with(|held| held.current)
    }

    /// The pending key's bytes, if there is one.
    #[must_use]
    pub fn pending_bytes(&self) -> Option<[u8; 32]> {
        self.with(|held| held.pending)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        f(&mut self.held.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The held keys, unless the source is unavailable.
    fn reach<T>(&self, f: impl FnOnce(&mut Held) -> T) -> Result<T, SecretsError> {
        self.with(|held| {
            if held.unavailable {
                Err(SecretsError::KeyUnavailable {
                    reason: "the fake key source is unavailable".to_owned(),
                })
            } else {
                Ok(f(held))
            }
        })
    }
}

/// A new key for `held`.
fn generate(held: &mut Held) -> [u8; 32] {
    held.generated = held.generated.wrapping_add(1);
    [held.generated; 32]
}

/// The key `bytes` stand for, or the error for a missing key.
fn present(bytes: Option<[u8; 32]>) -> Result<ProtectionKey, SecretsError> {
    bytes
        .map(ProtectionKey::from_bytes)
        .ok_or_else(|| SecretsError::KeyUnavailable {
            reason: "the fake key source holds no key".to_owned(),
        })
}

impl KeySource for FakeKeySource {
    fn key(&self) -> Result<ProtectionKey, SecretsError> {
        self.reach(|held| held.current).and_then(present)
    }

    fn key_or_create(&self) -> Result<ProtectionKey, SecretsError> {
        let platform = self.platform;
        self.reach(|held| {
            if platform && held.current.is_none() {
                held.current = Some(generate(held));
            }
            held.current
        })
        .and_then(present)
    }

    fn stage_new(&self) -> Result<ProtectionKey, SecretsError> {
        if !self.platform {
            return Err(SecretsError::KeyNotReplaceable);
        }
        self.reach(|held| {
            let key = generate(held);
            held.pending = Some(key);
            ProtectionKey::from_bytes(key)
        })
    }

    fn pending(&self) -> Result<Option<ProtectionKey>, SecretsError> {
        self.reach(|held| held.pending.map(ProtectionKey::from_bytes))
    }

    fn promote(&self) -> Result<(), SecretsError> {
        self.reach(|held| {
            if let Some(pending) = held.pending.take() {
                held.current = Some(pending);
            }
        })
    }
}
