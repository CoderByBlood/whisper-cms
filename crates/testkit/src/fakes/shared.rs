//! The fake of the `Shared` port.

use std::fmt;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use application::extensions::outbound::{Calls, Outbound};
use application::shared::Shared;

/// How long the fake sleeps at most before it looks again.
const NAP: Duration = Duration::from_millis(50);

/// Keeps a value behind one lock.
#[derive(Debug)]
pub struct FakeShared<V> {
    // Interior mutability: the port changes the value through `&self`, from several threads.
    value: Mutex<V>,
    bell: Condvar,
}

/// The calls to services, kept by the fake.
pub type FakeOutbound = Outbound<FakeShared<Calls>>;

impl<V> From<V> for FakeShared<V> {
    fn from(value: V) -> Self {
        Self {
            value: Mutex::new(value),
            bell: Condvar::new(),
        }
    }
}

impl<V: Send + fmt::Debug + 'static> Shared<V> for FakeShared<V> {
    fn change<R>(&self, change: impl FnOnce(&mut V) -> R) -> R {
        change(&mut self.value.lock().unwrap_or_else(PoisonError::into_inner))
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
        let mut value = self.value.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let late = until.is_some_and(|until| Instant::now() >= until);
            let found = look(&mut value);
            if late || found.is_some() {
                return found;
            }
            let left = until.map_or(NAP, |until| until.saturating_duration_since(Instant::now()));
            let waited = self.bell.wait_timeout(value, left.min(NAP));
            value = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}
