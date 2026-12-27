//! Places in the order of coming, for invocations and for whatever else costs much
//! (specs/031-feeds research R15).

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::places::{CostlyPlaces, Places};

/// Places that are given in the order of coming: nobody is overtaken again and again until its time is over.
#[derive(Debug)]
pub struct FairPlaces {
    allowed: CostlyPlaces,
    /// Interior mutability: threads take places and give them back.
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

impl FairPlaces {
    /// As many places as are `allowed`.
    #[must_use]
    pub fn new(allowed: CostlyPlaces) -> Self {
        Self {
            allowed,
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
}

impl Places for FairPlaces {
    fn enter(&self, patience: Duration) -> bool {
        let patience = patience.min(self.allowed.patience);
        let mut now = self.lock();
        if now.running < self.allowed.running {
            now.running += 1;
            return true;
        }
        if now.waiting.len() >= self.allowed.waiting {
            return false;
        }
        let turn = Arc::new(Condvar::new());
        now.waiting.push_back(Arc::clone(&turn));
        let waits = |now: &mut Queue| now.waiting.iter().any(|one| Arc::ptr_eq(one, &turn));
        let waited = turn.wait_timeout_while(now, patience, waits);
        now = waited.unwrap_or_else(PoisonError::into_inner).0;
        let before = now.waiting.len();
        now.waiting.retain(|one| !Arc::ptr_eq(one, &turn));
        // Who is no longer among those who wait was given a place.
        now.waiting.len() == before
    }

    fn leave(&self) {
        let mut now = self.lock();
        match now.waiting.pop_front() {
            Some(first) => first.notify_one(),
            None => now.running -= 1,
        }
    }
}
