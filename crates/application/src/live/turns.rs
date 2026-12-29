//! When a running server does what (specs/039-live-content-updates research R5, R9).

use std::time::{Duration, Instant};

/// What is next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// A look at the repository.
    Look,
    /// Tidying what the changes left behind.
    Tidy,
}

/// The order in which one thread looks and tidies.
///
/// ```
/// # use std::time::{Duration, Instant};
/// # use application::live::{Turn, Turns};
/// let start = Instant::now();
/// let minute = Duration::from_mins(1);
/// let turns = Turns::new(minute, start);
/// assert_eq!(turns.next(), (Turn::Look, start + minute));
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Turns {
    minute: Duration,
    looked: Instant,
    /// How many changes were taken up since the last tidying, and when the last one was.
    changes: u32,
    changed: Instant,
    /// How long the last tidying took.
    took: Duration,
}

impl Turns {
    /// As many changes are tidied up after, whether others follow or not: each leaves files.
    const CHANGES: u32 = 20;

    /// The part of a minute without a change after which there is tidying: 10 seconds.
    const QUIET: u32 = 6;

    /// How many times as long as the last tidying it is quiet before the next: what comes meanwhile has to wait for it,
    /// and it takes longer the larger the site is.
    const TIMES: u32 = 4;

    /// Begins `now`, with a look each `minute`.
    #[must_use]
    pub const fn new(minute: Duration, now: Instant) -> Self {
        Self {
            minute,
            looked: now,
            changes: 0,
            changed: now,
            took: Duration::ZERO,
        }
    }

    /// What is next, and when.
    #[must_use]
    pub fn next(&self) -> (Turn, Instant) {
        match self.changes {
            0 => (Turn::Look, self.looked + self.minute),
            changes if changes < Self::CHANGES => {
                let quiet = (self.minute / Self::QUIET).max(self.took * Self::TIMES);
                let (tidy, look) = (self.changed + quiet, self.looked + self.minute);
                if tidy <= look {
                    (Turn::Tidy, tidy)
                } else {
                    (Turn::Look, look)
                }
            }
            _ => (Turn::Tidy, self.changed),
        }
    }

    /// A look ended `now`, after which another commit is served if it `changed` something.
    pub const fn looked(&mut self, now: Instant, changed: bool) {
        self.looked = now;
        if changed {
            self.changes += 1;
            self.changed = now;
        }
    }

    /// The tidying is done, and `took` this long. If it was not possible, the next change leads to another.
    pub const fn tidied(&mut self, took: Duration) {
        self.took = took;
        self.changes = 0;
    }
}
