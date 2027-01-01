//! The in-memory fake of the `KeySource` port.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::secrets::{KeySource, NewKey, SecretsError};
use domain::secrets::{ProtectionKey, StoreId};

/// A step of a [`FakeKeySource`] that a test can make fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStep {
    /// `create`.
    Create,
    /// `stage`.
    Stage,
    /// `promote`.
    Promote,
}

/// The keys of one store.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    current: Option<[u8; 32]>,
    pending: Option<[u8; 32]>,
}

/// What a [`FakeKeySource`] holds.
#[derive(Debug, Default)]
struct Held {
    stores: BTreeMap<StoreId, Slot>,
    supplied: Option<[u8; 32]>,
    generated: u8,
    unavailable: bool,
    failing: Option<KeyStep>,
}

/// Keys in memory. One that *makes* keys has one for each store and changes it in two phases, as
/// `WhisperCMS`'s own key files do; a *supplied* one holds one key given to it, as the operator's key file or
/// variable does. Keys that are made are `[1; 32]`, `[2; 32]`, and so on, so tests can rebuild them. It can be
/// made unavailable, and one of its steps can be made to fail, as where a process was stopped.
#[derive(Debug)]
pub struct FakeKeySource {
    makes: bool,
    held: Mutex<Held>,
}

impl FakeKeySource {
    /// One that makes keys, and has none yet.
    #[must_use]
    pub fn making() -> Self {
        Self {
            makes: true,
            held: Mutex::default(),
        }
    }

    /// One that holds `key`, given as its bytes.
    #[must_use]
    pub fn supplied(key: [u8; 32]) -> Self {
        Self {
            makes: false,
            held: Mutex::new(Held {
                supplied: Some(key),
                ..Held::default()
            }),
        }
    }

    /// Makes every later call fail with [`SecretsError::KeyUnavailable`], or work again.
    pub fn set_unavailable(&self, unavailable: bool) {
        self.with(|held| held.unavailable = unavailable);
    }

    /// Makes `step` fail from now on, without doing anything, or none.
    pub fn set_failing(&self, step: Option<KeyStep>) {
        self.with(|held| held.failing = step);
    }

    /// Replaces the supplied key, or the current key of every store that has had one, as somebody who edits the
    /// key file would; `None` removes it.
    pub fn set_current(&self, key: Option<[u8; 32]>) {
        self.with(|held| {
            held.supplied = key.filter(|_| !self.makes);
            held.stores.values_mut().for_each(|slot| slot.current = key);
        });
    }

    /// Sets the pending key of every store that has had one, as an interrupted change leaves it.
    pub fn set_pending(&self, key: Option<[u8; 32]>) {
        self.with(|held| held.stores.values_mut().for_each(|slot| slot.pending = key));
    }

    /// The bytes of the supplied key, or of the current key of the first store, if there is one.
    #[must_use]
    pub fn current(&self) -> Option<[u8; 32]> {
        self.with(|held| held.supplied.or_else(|| first(held).current))
    }

    /// The bytes of the pending key of the first store, if there is one.
    #[must_use]
    pub fn pending_bytes(&self) -> Option<[u8; 32]> {
        self.with(|held| first(held).pending)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        f(&mut self.held.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The held keys, unless the source is unavailable or the step fails.
    fn reach<T>(
        &self,
        step: Option<KeyStep>,
        f: impl FnOnce(&mut Held) -> T,
    ) -> Result<T, SecretsError> {
        self.with(|held| {
            if held.unavailable || (step.is_some() && held.failing == step) {
                Err(unavailable("the fake key source is unavailable"))
            } else {
                Ok(f(held))
            }
        })
    }

    /// Makes a key and puts it where `slot` says.
    fn make(&self, store: StoreId, step: KeyStep) -> Result<NewKey, SecretsError> {
        self.reach(Some(step), |held| {
            held.generated = held.generated.wrapping_add(1);
            let key = [held.generated; 32];
            let slot = held.stores.entry(store).or_default();
            if step == KeyStep::Create {
                slot.current = Some(key);
            } else {
                slot.pending = Some(key);
            }
            NewKey {
                key: ProtectionKey::from_bytes(key),
                place: Some(format!("fake key of {store}")),
            }
        })
    }
}

/// The keys of the first store.
fn first(held: &Held) -> Slot {
    held.stores.values().next().copied().unwrap_or_default()
}

fn unavailable(reason: &str) -> SecretsError {
    SecretsError::KeyUnavailable {
        reason: reason.to_owned(),
    }
}

impl KeySource for FakeKeySource {
    fn key(&self, store: Option<StoreId>) -> Result<ProtectionKey, SecretsError> {
        self.reach(None, |held| {
            held.supplied.or_else(|| {
                let slot = store.and_then(|store| held.stores.get(&store));
                slot.and_then(|slot| slot.current)
            })
        })
        .and_then(|key| {
            key.map(ProtectionKey::from_bytes)
                .ok_or_else(|| unavailable("the fake key source holds no key"))
        })
    }

    fn create(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        if self.makes {
            self.make(store, KeyStep::Create)
        } else {
            self.key(Some(store)).map(|key| NewKey { key, place: None })
        }
    }

    fn stage(&self, store: StoreId) -> Result<NewKey, SecretsError> {
        if self.makes {
            self.make(store, KeyStep::Stage)
        } else {
            Err(SecretsError::KeyNotReplaceable)
        }
    }

    fn pending(&self, store: StoreId) -> Result<Option<ProtectionKey>, SecretsError> {
        self.reach(None, |held| {
            let slot = held.stores.get(&store);
            slot.and_then(|slot| slot.pending)
                .map(ProtectionKey::from_bytes)
        })
    }

    fn promote(&self, store: StoreId) -> Result<(), SecretsError> {
        self.reach(Some(KeyStep::Promote), |held| {
            let slot = held.stores.entry(store).or_default();
            slot.current = slot.pending.take().or(slot.current);
        })
    }
}
