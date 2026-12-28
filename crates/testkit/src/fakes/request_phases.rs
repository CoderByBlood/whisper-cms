//! The fake of the `RequestPhases` port.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use application::extensions::outbound::HandlerPlace;
use application::extensions::{
    AnswerFacts, EndpointAsked, EndpointOutcome, Reading, Registered, RequestFacts, RequestPhases,
    SentFacts, TraceHeaders,
};
use application::proposals::{BeforePage, Made};
use application::serving::FoundItem;
use domain::feed::FeedFormat;
use domain::policy::ExtensionId;
use domain::proposal::{AddedHeader, Detour, MenuProposal, WidgetProposal};
use domain::repository::CommitId;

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
        /// The format of the feed that it is for.
        feed: Option<FeedFormat>,
    },
    /// Request number `0` was proposed.
    Proposed(usize),
    /// Request number `0` was `1` to an endpoint.
    Served(usize, EndpointAsked),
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
    /// What is added to the menus of a page.
    pub entries: Vec<MenuProposal>,
    /// What is shown in the regions of a page.
    pub widgets: Vec<(ExtensionId, WidgetProposal)>,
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
    registered: Registered,
    /// What becomes of every request to an endpoint; that there was no place, unless it is told.
    outcome: Mutex<Option<EndpointOutcome>>,
    /// What requests to endpoints wait for in their handlers.
    handling: Mutex<Option<Gate>>,
    /// What the handlers of endpoints wait for without their place, and how long after that they wait
    /// for a place at most.
    waiting: Mutex<Option<(Gate, Duration)>>,
    /// Whether finalizing takes no time.
    quick: AtomicBool,
    /// Whether every request to an endpoint panics.
    panics: AtomicBool,
}

impl FakeRequestPhases {
    /// A fake with these endpoints.
    #[must_use]
    pub fn registering(registered: Registered) -> Self {
        Self {
            registered,
            ..Self::default()
        }
    }

    /// From now on, `outcome` becomes of every request to an endpoint.
    pub fn serve(&self, outcome: EndpointOutcome) {
        *self.outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    }

    /// From now on, the handlers of endpoints wait for `gate`.
    pub fn hold_handlers(&self, gate: &Gate) {
        *self.handling.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate.clone());
    }

    /// From now on, the handlers of endpoints wait for `gate` without their place, as for a service. When
    /// it takes longer than `time` until they have one again, there was none.
    pub fn hold_waits(&self, gate: &Gate, time: Duration) {
        let waiting = Some((gate.clone(), time));
        *self.waiting.lock().unwrap_or_else(PoisonError::into_inner) = waiting;
    }

    /// From now on, every request to an endpoint panics.
    pub fn panic_at_endpoints(&self) {
        self.panics.store(true, Ordering::Relaxed);
    }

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

    fn observed(
        &self,
        feed: Option<FeedFormat>,
        facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>),
    ) -> usize {
        let (request, item) = facts();
        let mut driven = self.lock();
        let number = driven
            .iter()
            .filter(|one| matches!(one, Driven::Observed { .. }))
            .count();
        driven.push(Driven::Observed {
            request,
            item,
            feed,
        });
        number
    }

    fn proposing(&self, state: &mut usize, _: &impl Reading) -> BeforePage {
        self.lock().push(Driven::Proposed(*state));
        let Doing {
            detour,
            entries,
            widgets,
            ..
        } = self.done();
        BeforePage {
            detour,
            entries,
            widgets,
        }
    }

    fn endpoints(&self) -> &Registered {
        &self.registered
    }

    fn serving(
        &self,
        state: &mut usize,
        asked: EndpointAsked,
        place: &mut impl HandlerPlace,
        _: &impl Reading,
    ) -> EndpointOutcome {
        self.lock().push(Driven::Served(*state, asked));
        if self.panics.load(Ordering::Relaxed) {
            std::panic::resume_unwind(Box::new("the fake was told to panic"));
        }
        let gate = self.handling.lock();
        let gate = gate.unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(gate) = gate {
            gate.pass();
        }
        let waiting = self.waiting.lock();
        let waiting = waiting.unwrap_or_else(PoisonError::into_inner).clone();
        let on = waiting.is_none_or(|(gate, time)| {
            let until = Instant::now() + time;
            place.without(until, || gate.pass()).is_some()
        });
        if !on {
            return EndpointOutcome::Busy;
        }
        let outcome = self.outcome.lock();
        let outcome = outcome.unwrap_or_else(PoisonError::into_inner).clone();
        outcome.unwrap_or(EndpointOutcome::Busy)
    }

    fn answering(&self, state: &mut usize, answer: impl FnOnce() -> AnswerFacts, _: &impl Reading) {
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
            Made::Detour(_) | Made::Endpoint => doing.trace,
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

    fn closing(&self, _: &CommitId, _: &impl Reading) {
        self.lock().push(Driven::Closing);
    }
}
