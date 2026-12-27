//! The fake of the `Places` port.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use application::places::{CostlyPlaces, Places};

/// Gives numbers to those who come, and lets them in by number.
#[derive(Debug)]
pub struct FakePlaces {
    allowed: CostlyPlaces,
    // Interior mutability: the port takes and gives back places through `&self`, from several threads.
    now: Mutex<Numbers>,
    bell: Condvar,
}

#[derive(Debug, Default)]
struct Numbers {
    running: usize,
    last: u64,
    waiting: Vec<u64>,
}

impl FakePlaces {
    /// Places for `running` at a time, while `waiting` others wait as long as `patience`.
    #[must_use]
    pub fn new(running: usize, waiting: usize, patience: Duration) -> Self {
        Self {
            allowed: CostlyPlaces {
                running,
                waiting,
                patience,
            },
            now: Mutex::default(),
            bell: Condvar::new(),
        }
    }

    /// One place, for which nobody waits.
    #[must_use]
    pub fn one() -> Self {
        Self::new(1, 0, Duration::ZERO)
    }

    /// How many run, and how many wait.
    #[must_use]
    pub fn busy(&self) -> (usize, usize) {
        let now = self.lock();
        (now.running, now.waiting.len())
    }

    fn lock(&self) -> MutexGuard<'_, Numbers> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Places for FakePlaces {
    fn enter(&self, patience: Duration) -> bool {
        let until = Instant::now() + patience.min(self.allowed.patience);
        let mut now = self.lock();
        if now.running < self.allowed.running {
            now.running += 1;
            return true;
        }
        if now.waiting.len() >= self.allowed.waiting {
            return false;
        }
        now.last += 1;
        let number = now.last;
        now.waiting.push(number);
        while now.waiting.contains(&number) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                now.waiting.retain(|other| *other != number);
                return false;
            }
            let waited = self.bell.wait_timeout(now, left);
            now = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }

    fn leave(&self) {
        let mut now = self.lock();
        if now.waiting.is_empty() {
            now.running -= 1;
        } else {
            // The place goes on to who came first, and is never free in between.
            now.waiting.remove(0);
        }
        drop(now);
        self.bell.notify_all();
    }
}
