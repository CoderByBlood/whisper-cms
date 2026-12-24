//! The calls of one plugin: those that wait, and the pauses of its services
//! (specs/028-outbound-network research R10).

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use domain::policy::ExtensionId;
use domain::service::{Attempt, Breaker, Outcome, ServiceCall, ServiceHost};

use super::room::{Room, Shares};
use super::{Ended, Origin};

/// How long a call waits after its first attempt, and after its second. There is no fourth.
const PAUSES: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(10)];

/// A call that was handed over.
#[derive(Debug)]
pub(super) struct Waiting {
    /// The number of its service.
    pub(super) number: usize,
    pub(super) origin: Origin,
    pub(super) call: Arc<ServiceCall>,
    pub(super) span: tracing::Span,
    /// How often it was tried.
    pub(super) attempts: u32,
    /// When it was tried first.
    pub(super) began: Option<Instant>,
    /// When it may be tried again.
    pub(super) not_before: Option<Instant>,
    /// What came of the last attempt.
    pub(super) last: Option<Outcome>,
}

impl Waiting {
    /// The time until it is tried again, if it still can be.
    pub(super) fn pause(&self) -> Option<Duration> {
        let before = usize::try_from(self.attempts).ok();
        let before = before.and_then(|attempts| attempts.checked_sub(1));
        before.and_then(|before| PAUSES.get(before)).copied()
    }

    /// Ends it at `now` with `outcome`, for the caller `at`, which is `plugin`.
    pub(super) fn end(
        self,
        at: usize,
        plugin: &ExtensionId,
        outcome: Outcome,
        now: Instant,
    ) -> Ended {
        let began = self.began.unwrap_or(now);
        Ended {
            caller: at,
            plugin: plugin.clone(),
            number: self.number,
            call: self.call,
            outcome,
            origin: self.origin.next(),
            span: self.span,
            attempts: self.attempts,
            time: now.saturating_duration_since(began),
        }
    }
}

/// An attempt that was begun.
#[derive(Debug)]
pub(super) struct UnderWay {
    /// The place of the plugin among the callers.
    pub(super) at: usize,
    pub(super) waiting: Waiting,
    pub(super) leave: Attempt,
}

/// The calls of one plugin.
#[derive(Debug, Default)]
pub(super) struct Queue {
    /// In their order. Those that are to be tried again are at the front.
    pub(super) waiting: VecDeque<Waiting>,
    pub(super) breakers: BTreeMap<ServiceHost, Breaker>,
    pub(super) room: Room,
}

impl Queue {
    /// Takes the first call that may be tried at `now`, if one more may be under way.
    pub(super) fn take(&mut self, shares: &Shares, now: Instant) -> Option<Waiting> {
        if !self.room.has_place(shares) {
            return None;
        }
        let ready = |one: &Waiting| one.not_before.is_none_or(|moment| moment <= now);
        let at = self.waiting.iter().position(ready);
        let waiting = at.and_then(|at| self.waiting.remove(at))?;
        self.room.begin();
        Some(waiting)
    }

    /// Lets the call that was `waiting`, and got `outcome`, wait for another attempt at `moment`.
    pub(super) fn again(&mut self, waiting: Waiting, outcome: Outcome, moment: Instant) {
        self.room.pause();
        self.waiting.push_front(Waiting {
            not_before: Some(moment),
            last: Some(outcome),
            ..waiting
        });
    }

    /// When the next call is to be tried again, if one more may be under way.
    pub(super) fn soonest(&self, shares: &Shares) -> Option<Instant> {
        let moments = self.waiting.iter().filter_map(|one| one.not_before);
        moments.min().filter(|_| self.room.has_place(shares))
    }
}
