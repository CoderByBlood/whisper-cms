//! Places for requests that cost much, which searches and feeds share
//! (specs/031-feeds research R15).

use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How many searches and feeds are made at the same time, and how many wait for a place, so that costly
/// ones leave processors for everything else.
#[derive(Debug)]
pub struct CostlyPlaces {
    /// How many may run.
    running: usize,
    /// How many may wait.
    waiting: usize,
    /// How long one waits.
    patience: Duration,
    now: Mutex<Queue>,
}

/// Who has a place now, and who waits for one.
#[derive(Debug, Default)]
struct Queue {
    /// How many places are taken.
    running: usize,
    /// Those who wait, the first to come first. A freed place is theirs in this order, and stays taken
    /// in between: if whoever comes at that moment got it, some would be overtaken again and again.
    waiting: VecDeque<Arc<Condvar>>,
}

/// A place for one search or feed, free again when this is dropped.
#[derive(Debug)]
pub struct Place<'a>(&'a CostlyPlaces);

impl Place<'_> {
    /// The turn of whatever is done with this place: it has come already.
    #[must_use]
    pub const fn turn(&self) -> Turn<'_> {
        Turn::Come(self)
    }
}

/// When something costly may run.
#[derive(Clone, Copy, Debug)]
pub enum Turn<'a> {
    /// Once there is one of these places for it.
    Wait(&'a CostlyPlaces),
    /// Now: it is part of what has this place. A second place would keep others waiting, and two that
    /// each hold one and wait for another would wait for each other.
    Come(&'a Place<'a>),
}

impl<'a> Turn<'a> {
    /// Waits for the turn, at most `patience`: the place that was taken for it, if it needed one.
    /// `None` when the turn did not come. Blocks.
    #[must_use]
    pub fn take(self, patience: Duration) -> Option<Option<Place<'a>>> {
        match self {
            Self::Wait(places) => places.take(patience).map(Some),
            Self::Come(_) => Some(None),
        }
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut now = self.0.lock();
        match now.waiting.pop_front() {
            Some(first) => first.notify_one(),
            None => now.running -= 1,
        }
    }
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
        let running = (processors.get() / 2).min(Self::RUNNING);
        Self::with(running, Self::WAITING, Self::PATIENCE)
    }

    /// Places for `running` at a time, at least one, while `waiting` others wait as long as `patience`.
    #[must_use]
    pub fn with(running: usize, waiting: usize, patience: Duration) -> Self {
        Self {
            running: running.max(1),
            waiting,
            patience,
            now: Mutex::default(),
        }
    }

    /// How many run, and how many wait.
    #[must_use]
    pub fn busy(&self) -> (usize, usize) {
        let now = self.lock();
        (now.running, now.waiting.len())
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The turn of something that has no place yet.
    #[must_use]
    pub const fn turn(&self) -> Turn<'_> {
        Turn::Wait(self)
    }

    /// A place, once there is one; `None` when too many wait, or it takes longer than `patience` or
    /// what these places allow. Blocks.
    #[must_use]
    pub fn take(&self, patience: Duration) -> Option<Place<'_>> {
        let patience = patience.min(self.patience);
        let mut now = self.lock();
        if now.running < self.running {
            now.running += 1;
            return Some(Place(self));
        }
        if now.waiting.len() >= self.waiting {
            return None;
        }
        let turn = Arc::new(Condvar::new());
        now.waiting.push_back(Arc::clone(&turn));
        let waits = |now: &mut Queue| now.waiting.iter().any(|one| Arc::ptr_eq(one, &turn));
        let waited = turn.wait_timeout_while(now, patience, waits);
        now = waited.unwrap_or_else(PoisonError::into_inner).0;
        let before = now.waiting.len();
        now.waiting.retain(|one| !Arc::ptr_eq(one, &turn));
        // Who is no longer among those who wait was given a place.
        (now.waiting.len() == before).then(|| Place(self))
    }
}
