//! When a service that fails is left alone (data-model.md, *States of a service*; FR-022).

use std::time::{Duration, Instant};

/// The failures in a row that pause a service.
const FAILURES: u32 = 5;

/// The first pause.
const SHORTEST: Duration = Duration::from_secs(30);

/// The longest pause.
const LONGEST: Duration = Duration::from_mins(10);

/// Leave to make one attempt, given by [`Breaker::may_try`].
#[derive(Debug, PartialEq, Eq)]
pub struct Attempt {
    /// Whether it decides if a pause is over.
    trial: bool,
}

impl Attempt {
    /// Uses it up, and says whether it decides if a pause is over.
    const fn decides(self) -> bool {
        self.trial
    }
}

/// What an attempt changed, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// The service is paused for this long.
    Paused(Duration),
    /// It works again.
    Works,
}

/// The state of a service for one plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Calls are made as usual; this many failed in a row.
    Closed { failures: u32 },
    /// None is made until then.
    Paused { until: Instant, pause: Duration },
    /// One is under way that decides.
    Trying { pause: Duration },
}

/// Counts the failures of a service, and pauses it. It is told every moment, and never asks for one.
#[derive(Debug, PartialEq, Eq)]
pub struct Breaker(State);

impl Default for Breaker {
    /// One without failures.
    fn default() -> Self {
        Self(State::Closed { failures: 0 })
    }
}

impl Breaker {
    /// Leave for an attempt at `now`, or `None` while the service is paused. When a pause is over, only
    /// one attempt gets it until [`Self::ended`] says how that one ended.
    ///
    /// ```
    /// use std::time::Instant;
    ///
    /// use domain::service::Breaker;
    ///
    /// let (mut breaker, now) = (Breaker::default(), Instant::now());
    /// for _ in 0..5 {
    ///     if let Some(attempt) = breaker.may_try(now) {
    ///         breaker.ended(attempt, false, now);
    ///     }
    /// }
    /// assert!(breaker.may_try(now).is_none());
    /// ```
    pub fn may_try(&mut self, now: Instant) -> Option<Attempt> {
        match self.0 {
            State::Closed { .. } => Some(Attempt { trial: false }),
            State::Paused { until, pause } if now >= until => {
                self.0 = State::Trying { pause };
                Some(Attempt { trial: true })
            }
            State::Paused { .. } | State::Trying { .. } => None,
        }
    }

    /// Takes note that `attempt` ended at `now`, `well` or not, and says what that changed. An attempt
    /// that began before a pause changes nothing after it.
    pub fn ended(&mut self, attempt: Attempt, well: bool, now: Instant) -> Option<Turn> {
        let trial = attempt.decides();
        let (state, turn) = match self.0 {
            State::Closed { .. } if well => (State::Closed { failures: 0 }, None),
            State::Closed { failures } if failures + 1 < FAILURES => {
                let failures = failures + 1;
                (State::Closed { failures }, None)
            }
            State::Closed { .. } => paused(SHORTEST, now),
            State::Trying { .. } if trial && well => {
                (State::Closed { failures: 0 }, Some(Turn::Works))
            }
            State::Trying { pause } if trial => paused((pause * 2).min(LONGEST), now),
            state => (state, None),
        };
        self.0 = state;
        turn
    }
}

/// The state of a service that is paused for `pause` from `now` on.
fn paused(pause: Duration, now: Instant) -> (State, Option<Turn>) {
    let until = now + pause;
    (State::Paused { until, pause }, Some(Turn::Paused(pause)))
}
