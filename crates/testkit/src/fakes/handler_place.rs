//! The fake of the `HandlerPlace` port.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Instant;

use application::extensions::outbound::HandlerPlace;

/// So many places for handlers.
#[derive(Clone, Debug)]
pub struct FakeHandlerPlaces(Arc<(Mutex<usize>, Condvar)>);

impl FakeHandlerPlaces {
    /// So many free places.
    #[must_use]
    pub fn new(count: usize) -> Self {
        Self(Arc::new((Mutex::new(count), Condvar::new())))
    }

    /// Takes a place, if one is free.
    #[must_use]
    pub fn take(&self) -> Option<FakeHandlerPlace> {
        let mut place = FakeHandlerPlace {
            places: self.clone(),
            held: false,
        };
        place.take(Instant::now()).then_some(place)
    }
}

/// One of the [`FakeHandlerPlaces`]. It is given back when this is dropped.
#[derive(Debug)]
pub struct FakeHandlerPlace {
    places: FakeHandlerPlaces,
    held: bool,
}

impl FakeHandlerPlace {
    /// Takes a place, if one is free until `until`.
    fn take(&mut self, until: Instant) -> bool {
        let (count, bell) = &*self.places.0;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let left = until.saturating_duration_since(Instant::now());
        let waited = bell.wait_timeout_while(count, left, |count| *count == 0);
        let (mut count, _) = waited.unwrap_or_else(PoisonError::into_inner);
        self.held = *count > 0;
        *count -= usize::from(self.held);
        self.held
    }

    /// Gives the place back, if it has one.
    fn give_back(&mut self) {
        let (count, bell) = &*self.places.0;
        *count.lock().unwrap_or_else(PoisonError::into_inner) += usize::from(self.held);
        self.held = false;
        bell.notify_one();
    }
}

impl Drop for FakeHandlerPlace {
    fn drop(&mut self) {
        self.give_back();
    }
}

impl HandlerPlace for FakeHandlerPlace {
    fn without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        self.give_back();
        let result = wait();
        self.take(until).then_some(result)
    }
}
