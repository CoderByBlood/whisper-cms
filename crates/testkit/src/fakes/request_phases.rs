//! The fake of the `RequestPhases` port.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::extensions::{AnswerFacts, RequestFacts, RequestPhases, SentFacts, TraceHeaders};
use application::proposals::Made;
use application::serving::FoundItem;
use domain::proposal::{AddedHeader, Detour};

use super::Gate;

/// One phase that a request was driven through. Requests are numbered from 0, in the order in which
/// they were observed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Driven {
    /// The request was observed with what it asked and what was found.
    Observed {
        /// What it asked.
        request: RequestFacts,
        /// What was found.
        item: Option<FoundItem>,
    },
    /// Request number `0` was proposed.
    Proposed(usize),
    /// Request number `0` is answered `1`.
    Answered(usize, AnswerFacts),
    /// Request number `0` was applied.
    Applied(usize),
    /// Request number `0` was finalized after `1` was sent.
    Finalized(usize, SentFacts),
    /// The server closed.
    Closing,
}

/// What is done to every request.
#[derive(Clone, Debug, Default)]
pub struct Doing {
    /// What is answered instead of a page.
    pub detour: Option<Detour>,
    /// What is added at the end of a page.
    pub html: String,
    /// The headers that are added to a page.
    pub headers: Vec<AddedHeader>,
    /// The headers that show what was done.
    pub trace: TraceHeaders,
}

/// Records each phase that it is driven through, and always wants to know the facts. Changes nothing,
/// unless it is told to.
#[derive(Debug, Default)]
pub struct FakeRequestPhases {
    doing: Mutex<Doing>,
    // Interior mutability: requests drive the phases through `&self` on many threads, and tests
    // inspect them afterwards. A `Mutex` keeps the fake `Sync`.
    driven: Mutex<Vec<Driven>>,
    finalized: Condvar,
    /// What requests wait for before they are finalized.
    gate: Mutex<Option<Gate>>,
    /// Whether finalizing takes no time.
    quick: AtomicBool,
}

impl FakeRequestPhases {
    /// Every phase so far, in order.
    #[must_use]
    pub fn driven(&self) -> Vec<Driven> {
        self.lock().clone()
    }

    /// Every phase, once `count` requests were finalized or `within` has passed.
    #[must_use]
    pub fn after(&self, count: usize, within: Duration) -> Vec<Driven> {
        let finalized = |driven: &mut Vec<Driven>| {
            let done = driven
                .iter()
                .filter(|one| matches!(one, Driven::Finalized(..)));
            done.count() < count
        };
        let waited = self
            .finalized
            .wait_timeout_while(self.lock(), within, finalized);
        let (driven, _) = waited.unwrap_or_else(PoisonError::into_inner);
        driven.clone()
    }

    /// From now on, requests wait for `gate` before they are finalized.
    pub fn hold(&self, gate: &Gate) {
        *self.gate.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate.clone());
    }

    /// From now on, `doing` is done to every request.
    pub fn doing(&self, doing: Doing) {
        *self.doing.lock().unwrap_or_else(PoisonError::into_inner) = doing;
    }

    fn done(&self) -> Doing {
        let doing = self.doing.lock();
        doing.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// From now on, finalizing takes no time, as when nobody hears what was sent.
    pub fn finalize_quickly(&self) {
        self.quick.store(true, Ordering::Relaxed);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Driven>> {
        self.driven.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RequestPhases for FakeRequestPhases {
    type State = usize;

    fn observed(&self, facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> usize {
        let (request, item) = facts();
        let mut driven = self.lock();
        let number = driven
            .iter()
            .filter(|one| matches!(one, Driven::Observed { .. }))
            .count();
        driven.push(Driven::Observed { request, item });
        number
    }

    fn proposing(&self, state: &mut usize) -> Option<Detour> {
        self.lock().push(Driven::Proposed(*state));
        self.done().detour
    }

    fn answering(&self, state: &mut usize, answer: impl FnOnce() -> AnswerFacts) {
        self.lock().push(Driven::Answered(*state, answer()));
    }

    fn applying(&self, state: &mut usize, made: Made<'_>) -> TraceHeaders {
        self.lock().push(Driven::Applied(*state));
        let doing = self.done();
        match made {
            Made::Page(page) => {
                page.html.push_str(&doing.html);
                page.added.extend(doing.headers);
                doing.trace
            }
            Made::Detour(_) => doing.trace,
            Made::Other => Vec::new(),
        }
    }

    fn finalizes(&self) -> bool {
        !self.quick.load(Ordering::Relaxed)
    }

    fn finalizing(&self, state: usize, sent: SentFacts) {
        let gate = self
            .gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(gate) = gate {
            gate.pass();
        }
        self.lock().push(Driven::Finalized(state, sent));
        self.finalized.notify_all();
    }

    fn closing(&self) {
        self.lock().push(Driven::Closing);
    }
}
