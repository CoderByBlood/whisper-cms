//! Places for what costs much, such as searches and feeds, which share them
//! (specs/031-feeds research R15).

use std::num::NonZeroUsize;
use std::time::Duration;

/// A number of places, each for one thing that costs much, so that such things leave processors for everything
/// else. Who comes while none is free waits for one.
pub trait Places: Send + Sync {
    /// Takes a place, for which this waits at most `patience`, and no longer than these places allow. Gives
    /// whether there was one: there is none when too many wait already, or it takes too long. Who came first
    /// gets the first place that is given back. Blocks.
    ///
    /// Whoever got one calls [`Self::leave`] once.
    fn enter(&self, patience: Duration) -> bool;

    /// Gives a place back.
    fn leave(&self);

    /// A place, as [`Self::enter`] gives it, which is given back when it is dropped.
    #[must_use]
    fn take(&self, patience: Duration) -> Option<Place<'_, Self>>
    where
        Self: Sized,
    {
        self.enter(patience).then(|| Place(self))
    }

    /// The turn of something that has no place yet.
    fn turn(&self) -> Turn<'_, Self>
    where
        Self: Sized,
    {
        Turn::Wait(self)
    }
}

/// A place, free again when this is dropped.
#[derive(Debug)]
pub struct Place<'a, Q: Places>(&'a Q);

impl<Q: Places> Place<'_, Q> {
    /// The turn of whatever is done with this place: it has come already.
    #[must_use]
    pub const fn turn(&self) -> Turn<'_, Q> {
        Turn::Come(self)
    }
}

impl<Q: Places> Drop for Place<'_, Q> {
    fn drop(&mut self) {
        self.0.leave();
    }
}

/// When something costly may run.
#[derive(Debug)]
pub enum Turn<'a, Q: Places> {
    /// Once there is one of these places for it.
    Wait(&'a Q),
    /// Now: it is part of what has this place. A second place would keep others waiting, and two that
    /// each hold one and wait for another would wait for each other.
    Come(&'a Place<'a, Q>),
}

impl<Q: Places> Clone for Turn<'_, Q> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Q: Places> Copy for Turn<'_, Q> {}

impl<'a, Q: Places> Turn<'a, Q> {
    /// Waits for the turn, at most `patience`: the place that was taken for it, if it needed one.
    /// `None` when the turn did not come. Blocks.
    #[must_use]
    pub fn take(self, patience: Duration) -> Option<Option<Place<'a, Q>>> {
        match self {
            Self::Wait(places) => places.take(patience).map(Some),
            Self::Come(_) => Some(None),
        }
    }
}

/// How many places a server has for searches and feeds, and who waits for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostlyPlaces {
    /// How many may run.
    pub running: usize,
    /// How many may wait.
    pub waiting: usize,
    /// How long one waits.
    pub patience: Duration,
}

impl CostlyPlaces {
    /// How many run at most, on whatever machine.
    pub const RUNNING: usize = 8;
    /// How many wait at most: fifty visitors may search at once, and with those that run they
    /// leave an eighth of the 64 threads that answer requests for everything else.
    pub const WAITING: usize = 48;
    /// How long one waits at most.
    pub const PATIENCE: Duration = Duration::from_secs(1);
    /// How long the search of a theme's handler waits at most, which has a tenth of a second for
    /// everything, and holds a place that readers need.
    pub const HURRY: Duration = Duration::from_millis(20);

    /// Places for half of `processors`, at least one and at most [`Self::RUNNING`].
    #[must_use]
    pub fn new(processors: NonZeroUsize) -> Self {
        Self {
            running: (processors.get() / 2).clamp(1, Self::RUNNING),
            waiting: Self::WAITING,
            patience: Self::PATIENCE,
        }
    }
}

/// The places of a command, which does one thing after the other: there is always one.
///
/// ```
/// use std::time::Duration;
///
/// use application::places::{Alone, Places};
///
/// assert!(Alone.take(Duration::ZERO).is_some());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Alone;

impl Places for Alone {
    fn enter(&self, _: Duration) -> bool {
        true
    }

    fn leave(&self) {}
}
