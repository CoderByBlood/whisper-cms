//! When a running server fetches from its remote (specs/039-live-content-updates research R10).

use std::time::{Duration, Instant};

/// What happened to who fetches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The host of the remote said that something was pushed.
    Notice,
    /// A fetch ended, and brought what the remote has.
    Fetched,
    /// A fetch failed, or took too long.
    Failed,
}

/// The pauses after failures, one after the other: 1, 2, 4, 8, 16, and 32 minutes. Then there is no other try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tries {
    minute: Duration,
    /// How many failed.
    failures: u32,
}

impl Tries {
    /// None failed so far. The pauses are of so many times this `minute`.
    pub(super) const fn new(minute: Duration) -> Self {
        Self {
            minute,
            failures: 0,
        }
    }

    /// Another one failed. Gives the pause before the next, if there is to be one; otherwise it is as at the beginning.
    pub(super) fn failed(&mut self) -> Option<Duration> {
        let pause = self.minute * 2_u32.pow(self.failures);
        self.failures += 1;
        let again = self.failures <= Following::TRIES;
        if !again {
            self.failures = 0;
        }
        again.then_some(pause)
    }
}

/// When one thread fetches next. It fetches after a notice, and not by itself; after a failure it tries again, six times
/// at most. What comes while it fetches it learns afterwards, so that there is never more than one fetch at a time.
///
/// ```
/// # use std::time::{Duration, Instant};
/// # use application::live::{Event, Following};
/// let start = Instant::now();
/// let following = Following::new(Duration::from_mins(1));
/// assert_eq!(following.next(), None);
/// assert_eq!(following.after(Event::Notice, start).next(), Some(start));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Following {
    /// The fetches that failed, one after the other.
    tries: Tries,
    /// When the last fetch ended.
    ended: Option<Instant>,
    next: Option<Instant>,
}

impl Following {
    /// How often it tries again after a failure: after 1, 2, 4, 8, 16, and 32 minutes.
    pub const TRIES: u32 = 6;

    /// The part of a minute that is at least between two fetches: 5 seconds.
    const BETWEEN: u32 = 12;

    /// One that waits for a notice, with pauses of so many times this `minute`.
    #[must_use]
    pub const fn new(minute: Duration) -> Self {
        Self {
            tries: Tries::new(minute),
            ended: None,
            next: None,
        }
    }

    /// When the next fetch is due; `None` until the next notice.
    #[must_use]
    pub const fn next(&self) -> Option<Instant> {
        self.next
    }

    /// The same once `event` happened `now`.
    #[must_use]
    pub fn after(self, event: Event, now: Instant) -> Self {
        let ended = Some(now);
        match event {
            Event::Notice => {
                let Tries { minute, failures } = self.tries;
                let pause = if failures > 0 {
                    minute
                } else {
                    minute / Self::BETWEEN
                };
                let soonest = self.ended.map_or(now, |ended| now.max(ended + pause));
                // One that is due already is not put off.
                let next = self.next.map_or(soonest, |next| next.min(soonest));
                Self {
                    next: Some(next),
                    ..self
                }
            }
            Event::Failed => {
                let mut tries = self.tries;
                let next = tries.failed().map(|pause| now + pause);
                Self { tries, ended, next }
            }
            Event::Fetched => Self {
                tries: Tries::new(self.tries.minute),
                ended,
                next: None,
            },
        }
    }
}
