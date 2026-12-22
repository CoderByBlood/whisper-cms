//! The fake of the `RequestPhases` port.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use application::extensions::{AnswerFacts, RequestFacts, RequestPhases, SentFacts};
use application::serving::FoundItem;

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

/// Records each phase that it is driven through, and always wants to know the facts.
#[derive(Debug, Default)]
pub struct FakeRequestPhases {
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

    fn proposing(&self, state: &mut usize) {
        self.lock().push(Driven::Proposed(*state));
    }

    fn answering(&self, state: &mut usize, answer: impl FnOnce() -> AnswerFacts) {
        self.lock().push(Driven::Answered(*state, answer()));
    }

    fn applying(&self, state: &mut usize) {
        self.lock().push(Driven::Applied(*state));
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
