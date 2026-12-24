//! How many invocations run at the same moment (research R5).

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Instant;

use application::extensions::outbound::HandlerPlace;

/// A number of places, each for one invocation.
#[derive(Debug)]
pub struct Places {
    free: Mutex<usize>,
    freed: Condvar,
}

/// The place of an invocation, which it can be without for a while.
#[derive(Debug)]
pub struct Held<'a> {
    places: &'a Places,
    /// `None` only while it waits, and after no place was free again in time.
    place: Option<Place<'a>>,
}

impl HandlerPlace for Held<'_> {
    fn without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        self.place = None;
        let result = wait();
        self.place = self.places.take(until);
        self.place.as_ref().map(|_| result)
    }
}

/// A place that is taken, and free again when this is dropped.
#[derive(Debug)]
struct Place<'a>(&'a Places);

impl Places {
    /// `count` free places.
    pub const fn new(count: usize) -> Self {
        Self {
            free: Mutex::new(count),
            freed: Condvar::new(),
        }
    }

    /// A place for an invocation, for which this waits until `deadline` at most.
    pub fn hold(&self, deadline: Instant) -> Option<Held<'_>> {
        self.take(deadline).map(|place| Held {
            places: self,
            place: Some(place),
        })
    }

    /// A free place, for which this waits until `deadline` at most.
    fn take(&self, deadline: Instant) -> Option<Place<'_>> {
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let wait = deadline.saturating_duration_since(Instant::now());
        let (mut free, _) = self
            .freed
            .wait_timeout_while(free, wait, |free| *free == 0)
            .unwrap_or_else(PoisonError::into_inner);
        let left = free.checked_sub(1)?;
        *free = left;
        Some(Place(self))
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}
