//! Quarantine: when an extension that fails is not invoked any more, and when it is tried again
//! (specs/021-extension-sandbox-host data-model.md `Health`).
//!
//! Every moment is the time since some beginning that the caller keeps to, such as the server's start.

use std::time::Duration;

use super::Ending;

/// Whether an extension may be invoked, judged by how its last invocations ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health(State);

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    /// In use, with the moments of its last failures.
    Working(Vec<Duration>),
    /// In quarantine, with its length.
    Resting { until: Duration, wait: Duration },
    /// Invoked once to see whether the quarantine can end.
    OnTrial { since: Duration, wait: Duration },
}

impl Default for Health {
    /// That of an extension that never failed.
    fn default() -> Self {
        Self(State::Working(Vec::new()))
    }
}

/// The leave to invoke an extension once, to be given back with how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admission {
    trial: Option<Duration>,
}

impl Admission {
    /// Whether the invocation decides about the end of a quarantine.
    #[must_use]
    pub const fn is_trial(&self) -> bool {
        self.trial.is_some()
    }
}

/// How an invocation changed the quarantine of its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarantineChange {
    /// It began, and the extension is tried again after `wait`.
    Began {
        /// How long it is not invoked.
        wait: Duration,
    },
    /// The trial failed, and the extension is tried again after `wait`.
    Extended {
        /// How long it is not invoked.
        wait: Duration,
    },
    /// The trial came to its end: the extension is in use again.
    Ended,
}

impl Health {
    /// How many failures in [`Self::WINDOW`] begin a quarantine.
    pub const FAILURES: usize = 5;
    /// The time in which failures count together.
    pub const WINDOW: Duration = Duration::from_mins(1);
    /// The length of the first quarantine. Each further one is twice as long.
    pub const FIRST_WAIT: Duration = Duration::from_mins(1);
    /// The longest quarantine.
    pub const LONGEST_WAIT: Duration = Duration::from_hours(1);
    /// When a trial of which nothing is heard is given up. It is longer than any invocation can take: a second by
    /// the clock, and the three seconds that the handler of an endpoint may wait for services. So there is never
    /// a second trial beside one that still runs.
    pub const TRIAL: Duration = Duration::from_secs(5);

    /// Whether the extension may be invoked at `now`.
    ///
    /// ```
    /// use std::time::Duration;
    /// use domain::extension::{Ending, Health};
    ///
    /// let now = Duration::from_secs(10);
    /// let health = (0..Health::FAILURES).fold(Health::default(), |health, _| {
    ///     let (health, admission) = health.admit(now);
    ///     health.after(admission.unwrap(), &Ending::OutOfWork, now).0
    /// });
    /// assert_eq!(health.admit(now).1, Err(now + Health::FIRST_WAIT));
    /// ```
    ///
    /// # Errors
    ///
    /// The moment at which it may be tried again, when it is in quarantine.
    #[must_use = "the returned health has to replace this one"]
    pub fn admit(self, now: Duration) -> (Self, Result<Admission, Duration>) {
        let (over, wait) = match self.0 {
            State::Working(_) => return (self, Ok(Admission { trial: None })),
            State::Resting { until, wait } => (until, wait),
            State::OnTrial { since, wait } => (since + Self::TRIAL, wait),
        };
        if now < over {
            return (self, Err(over));
        }
        let trial = Admission { trial: Some(now) };
        (Self(State::OnTrial { since: now, wait }), Ok(trial))
    }

    /// Whether the extension is in quarantine at `now`. It does not count as an attempt.
    ///
    /// ```
    /// use std::time::Duration;
    /// use domain::extension::Health;
    ///
    /// assert!(!Health::default().rests(Duration::ZERO));
    /// ```
    #[must_use]
    pub fn rests(&self, now: Duration) -> bool {
        self.clone().admit(now).1.is_err()
    }

    /// This health after the invocation of `admission` ended as `ending` at `now`, and what that
    /// changed. What was admitted before a quarantine and ends in it changes nothing.
    #[must_use = "the returned health has to replace this one"]
    pub fn after(
        self,
        admission: Admission,
        ending: &Ending,
        now: Duration,
    ) -> (Self, Option<QuarantineChange>) {
        let rest = |wait| {
            let until = now + wait;
            Self(State::Resting { until, wait })
        };
        match self.0 {
            State::Working(failures) if ending.is_failure() => {
                let mut recent: Vec<_> = failures
                    .into_iter()
                    .filter(|then| now.saturating_sub(*then) < Self::WINDOW)
                    .chain([now])
                    .collect();
                if recent.len() >= Self::FAILURES {
                    let wait = Self::FIRST_WAIT;
                    return (rest(wait), Some(QuarantineChange::Began { wait }));
                }
                recent.sort();
                (Self(State::Working(recent)), None)
            }
            State::OnTrial { since, wait } if admission.trial == Some(since) => match ending {
                Ending::Completed => (Self::default(), Some(QuarantineChange::Ended)),
                // It was none: the next invocation is the trial.
                Ending::Busy | Ending::UsedUp | Ending::Overdue => {
                    (Self(State::Resting { until: now, wait }), None)
                }
                Ending::Fault { .. }
                | Ending::OutOfWork
                | Ending::OutOfTime
                | Ending::BadAnswer { .. } => {
                    let wait = Self::LONGEST_WAIT.min(wait * 2);
                    (rest(wait), Some(QuarantineChange::Extended { wait }))
                }
            },
            state => (Self(state), None),
        }
    }
}
