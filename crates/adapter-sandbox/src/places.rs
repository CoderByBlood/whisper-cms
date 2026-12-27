//! How many invocations run at the same moment (research R5).

use std::time::{Duration, Instant};

use application::extensions::outbound::HandlerPlace;
use application::places::{CostlyPlaces, Place, Places as _};
use domain::extension::Ending;

use crate::fair::FairPlaces;

/// A number of places, each for one invocation. Who waits gets one in the order of coming: nobody is overtaken
/// again and again until its time is over.
#[derive(Debug)]
pub struct Places(FairPlaces);

/// The place of an invocation, which it can be without for a while.
#[derive(Debug)]
pub struct Held<'a> {
    places: &'a Places,
    /// `None` only while it waits, and after no place was free again in time.
    place: Option<Place<'a, FairPlaces>>,
}

impl HandlerPlace for Held<'_> {
    fn without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        self.place = None;
        let result = wait();
        self.place = self.places.take(until);
        self.place.as_ref().map(|_| result)
    }
}

impl Places {
    /// `count` free places.
    pub fn new(count: usize) -> Self {
        Self(FairPlaces::new(CostlyPlaces {
            running: count,
            waiting: usize::MAX,
            patience: Duration::MAX,
        }))
    }

    /// A place for an invocation, for which this waits until `deadline` at most.
    fn hold(&self, deadline: Instant) -> Option<Held<'_>> {
        self.take(deadline).map(|place| Held {
            places: self,
            place: Some(place),
        })
    }

    /// A place for an invocation that `began` and is over once `clock` has gone by, or how it ends without one.
    pub fn within(&self, began: Instant, clock: Duration) -> Result<Held<'_>, Ending> {
        if clock.is_zero() {
            // Others took all of the request's time.
            return Err(Ending::Overdue);
        }
        self.hold(began + clock).ok_or(Ending::Busy)
    }

    /// A free place, for which this waits until `deadline` at most.
    fn take(&self, deadline: Instant) -> Option<Place<'_, FairPlaces>> {
        self.0
            .take(deadline.saturating_duration_since(Instant::now()))
    }
}
