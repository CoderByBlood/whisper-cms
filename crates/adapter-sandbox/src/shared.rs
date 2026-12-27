//! A value that several threads change (specs/021-extension-sandbox-host research R10).

use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use application::shared::Shared;

/// Keeps a value behind a lock, with a bell for those who wait for a change.
#[derive(Debug, Default)]
pub struct Locked<V> {
    /// Interior mutability: this is what the port is for.
    value: Mutex<V>,
    bell: Condvar,
}

impl<V> Locked<V> {
    fn lock(&self) -> MutexGuard<'_, V> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<V> From<V> for Locked<V> {
    fn from(value: V) -> Self {
        Self {
            value: Mutex::new(value),
            bell: Condvar::new(),
        }
    }
}

impl<V: Send + fmt::Debug + 'static> Shared<V> for Locked<V> {
    fn change<R>(&self, change: impl FnOnce(&mut V) -> R) -> R {
        change(&mut self.lock())
    }

    fn tell<R>(&self, change: impl FnOnce(&mut V) -> R) -> R {
        let result = self.change(change);
        self.bell.notify_all();
        result
    }

    fn wait<R>(
        &self,
        until: Option<Instant>,
        mut look: impl FnMut(&mut V) -> Option<R>,
    ) -> Option<R> {
        let mut value = self.lock();
        loop {
            if let Some(found) = look(&mut value) {
                return Some(found);
            }
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            value = match left {
                Some(Duration::ZERO) => return None,
                Some(left) => {
                    let waited = self.bell.wait_timeout(value, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let waited = self.bell.wait(value);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }
}
