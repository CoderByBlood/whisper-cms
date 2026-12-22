//! Dispatching events to the extensions that subscribe to them, and the phases of a request
//! (specs/022-event-bus-phases research R7 to R10).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use domain::extension::{Event, EventName, InvocationLimits, RequestBudget, Subscriptions};
use domain::policy::ExtensionId;
use domain::repository::CommitId;

use super::{
    Call, ExtensionStates, InvokePorts, Invoked, LoadedExtension, LoadedExtensions, Sandbox, invoke,
};
use crate::serving::FoundItem;
use crate::telemetry::catalogue::{EXTENSION_DISPATCH_DURATION, EXTENSION_HANDLED};
use crate::telemetry::{Label, Metrics};

/// The subscriptions of `extensions`: the events that each lists in its manifest, without those of
/// requests when it is not granted what they need.
#[must_use]
pub fn subscriptions<L, C>(extensions: &LoadedExtensions<L, C>) -> Subscriptions {
    let events: Vec<_> = extensions
        .loaded
        .iter()
        .map(|one| (one.id(), received(one)))
        .collect();
    Subscriptions::new(events.iter().map(|(id, events)| (*id, events)))
}

/// The events that `extension` receives.
fn received<L, C>(extension: &LoadedExtension<L, C>) -> BTreeSet<EventName> {
    let (received, _) = sorted(extension);
    received
}

/// The events that `extension` subscribes to: those it receives, and those it is not granted what
/// they need for.
fn sorted<L, C>(extension: &LoadedExtension<L, C>) -> (BTreeSet<EventName>, Vec<EventName>) {
    let granted = extension.access.granted();
    let manifest = extension.package.manifest();
    let events = manifest.events.iter().copied();
    let (received, left_out): (BTreeSet<_>, BTreeSet<_>) =
        events.partition(|event| event.needs().is_none_or(|needed| granted.contains(&needed)));
    (received, left_out.into_iter().collect())
}

/// The subscriptions of a loaded extension that it does not get, as the policy does not grant
/// what they need: an optional `observe-requests` (specs/022-event-bus-phases US4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    /// The extension.
    pub extension: ExtensionId,
    /// The events it subscribes to and does not get, in their order.
    pub events: Vec<EventName>,
}

/// The subscriptions of `extensions` that are left out, in the order of the extensions' names.
#[must_use]
pub fn subscriptions_left_out<L, C>(extensions: &LoadedExtensions<L, C>) -> Vec<LeftOut> {
    let loaded = extensions.loaded.iter();
    loaded
        .filter_map(|one| {
            let (_, events) = sorted(one);
            (!events.is_empty()).then(|| LeftOut {
                extension: one.id().clone(),
                events,
            })
        })
        .collect()
}

/// What a visitor asked for, as it arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestFacts {
    /// Its method, such as `GET`.
    pub method: String,
    /// Its path, as it was sent.
    pub path: String,
    /// Its query, without the `?`.
    pub query: Option<String>,
    /// Its headers, in their order, with their names in lower case. Only some are passed on.
    pub headers: Vec<(String, Vec<u8>)>,
}

/// What a visitor is answered, before it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerFacts {
    /// Its status.
    pub status: u16,
    /// Its headers, in their order, with their names in lower case. Only some are passed on.
    pub headers: Vec<(String, Vec<u8>)>,
}

/// What was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentFacts {
    /// The status of the answer.
    pub status: u16,
    /// The bytes of the body that were written.
    pub bytes: u64,
    /// Whether the body was written to its end.
    pub complete: bool,
    /// The time from the request's admission to the end.
    pub time: Duration,
}

/// A request that was observed.
#[derive(Debug)]
#[must_use]
pub struct Observed<S>(S);

/// A request whose handlers proposed what they would change.
#[derive(Debug)]
#[must_use]
pub struct Proposed<S>(S);

/// A request whose answer was made.
#[derive(Debug)]
#[must_use]
pub struct Answered<S>(S);

/// A request whose answer was applied.
#[derive(Debug)]
#[must_use]
pub struct Applied<S>(S);

/// The phases of every request that a server answers, in their order: `observe`, `propose`,
/// `answer`, `apply`, and after the answer was sent, `finalize`. Each phase can only be reached from the one
/// before, once, as each gives what only the next one takes.
///
/// An implementation provides what happens in each phase; the phases themselves are given:
///
/// ```
/// use application::extensions::{AnswerFacts, RequestFacts, RequestPhases, SentFacts};
/// use application::serving::FoundItem;
///
/// struct Counted;
///
/// impl RequestPhases for Counted {
///     type State = u8;
///     fn observed(&self, _: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> u8 {
///         1
///     }
///     fn proposing(&self, state: &mut u8) {
///         *state += 1;
///     }
///     fn answering(&self, state: &mut u8, _: impl FnOnce() -> AnswerFacts) {
///         *state += 1;
///     }
///     fn applying(&self, state: &mut u8) {
///         *state += 1;
///     }
///     fn finalizes(&self) -> bool {
///         false
///     }
///     fn finalizing(&self, state: u8, _: SentFacts) {
///         assert_eq!(state, 4);
///     }
/// }
///
/// let phases = Counted;
/// let sent = SentFacts { status: 200, bytes: 0, complete: true, time: Default::default() };
/// let observed = phases.observe(|| unreachable!("not asked for"));
/// let proposed = phases.propose(observed);
/// let (answered, page) = phases.answer(proposed, || "page", |_| unreachable!("nor this"));
/// phases.finalize(phases.apply(answered), sent);
/// assert_eq!(page, "page");
/// ```
///
/// No phase can be skipped (specs/022-event-bus-phases FR-009): not `propose`,
///
/// ```compile_fail,E0308
/// # use application::extensions::{AnswerFacts, RequestPhases};
/// fn skipping<P: RequestPhases>(phases: &P, facts: fn(&()) -> AnswerFacts) {
///     let observed = phases.observe(|| unreachable!("not asked for"));
///     let answered = phases.answer(observed, || (), facts);
/// }
/// ```
///
/// and not `answer`, in which the theme answers (specs/025-theme-runtime research R10),
///
/// ```compile_fail,E0308
/// # use application::extensions::RequestPhases;
/// fn skipping<P: RequestPhases>(phases: &P) {
///     let observed = phases.observe(|| unreachable!("not asked for"));
///     let applied = phases.apply(phases.propose(observed));
/// }
/// ```
///
/// nor made up:
///
/// ```compile_fail,E0423
/// use application::extensions::Proposed;
///
/// let proposed = Proposed(1_u8);
/// ```
pub trait RequestPhases: Send + Sync + 'static {
    /// What is kept of a request from one phase to the next.
    type State: Send + 'static;

    /// Gathers the request and the item that was found at its address, if any, which `facts`
    /// gives if they are needed.
    fn observed(&self, facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> Self::State;

    /// Runs the handlers that see the request before it is answered.
    fn proposing(&self, state: &mut Self::State);

    /// Runs the handlers that see the answer before it is sent, which `answer` gives if it is
    /// needed.
    fn answering(&self, state: &mut Self::State, answer: impl FnOnce() -> AnswerFacts);

    /// Applies what was proposed to the answer.
    fn applying(&self, state: &mut Self::State);

    /// Runs the handlers that see what was sent.
    fn finalizing(&self, state: Self::State, sent: SentFacts);

    /// Whether finalizing may take a while, because handlers run in it. If not, the server finalizes
    /// where it is, without a thread that may block.
    fn finalizes(&self) -> bool;

    /// The server takes no more requests and finishes those in progress. It is told once, on a
    /// thread of its own that may block, and waits for this as for the requests.
    fn closing(&self) {}

    /// The phase `observe`.
    fn observe(
        &self,
        facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>),
    ) -> Observed<Self::State> {
        Observed(self.observed(facts))
    }

    /// The phase `propose`, after `observe`.
    fn propose(&self, observed: Observed<Self::State>) -> Proposed<Self::State> {
        let Observed(mut state) = observed;
        self.proposing(&mut state);
        Proposed(state)
    }

    /// The phase `answer`, after `propose`: `make` makes the answer, which `facts` tells of.
    fn answer<R>(
        &self,
        proposed: Proposed<Self::State>,
        make: impl FnOnce() -> R,
        facts: impl FnOnce(&R) -> AnswerFacts,
    ) -> (Answered<Self::State>, R) {
        let Proposed(mut state) = proposed;
        let answer = make();
        self.answering(&mut state, || facts(&answer));
        (Answered(state), answer)
    }

    /// The phase `apply`, after `answer`.
    fn apply(&self, answered: Answered<Self::State>) -> Applied<Self::State> {
        let Answered(mut state) = answered;
        self.applying(&mut state);
        Applied(state)
    }

    /// The phase `finalize`, after `apply`, when the answer was sent.
    fn finalize(&self, applied: Applied<Self::State>, sent: SentFacts) {
        let Applied(state) = applied;
        self.finalizing(state, sent);
    }
}

/// The events of one request that are to be dispatched before it is answered, in their order. Only
/// the bus reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestEvents(Vec<Event>);

/// `headers` as events take them.
fn pairs(headers: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
    headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_slice()))
        .collect()
}

/// Dispatches events to the extensions that subscribe to them: each handler in the order of the
/// extensions' names, with its share of the budget. `C` is the compiled templates of a theme, which
/// the bus keeps with its extension for as long as it runs.
#[derive(Debug)]
pub struct EventBus<S: Sandbox, T, M, C = ()> {
    sandbox: S,
    states: T,
    metrics: M,
    extensions: LoadedExtensions<S::Module, C>,
    subscriptions: Subscriptions,
    /// The share of each handler of the events before an answer, and of `response.sent`.
    shares: [(u64, Duration); 2],
    began: Instant,
    /// The served commit, which the system events carry.
    commit: CommitId,
}

impl<S, T, M, C> EventBus<S, T, M, C>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
{
    /// A bus for `extensions` of the served `commit`, which runs them in `sandbox`, remembers how
    /// they do in `states`, and counts in `metrics`.
    pub fn new(
        sandbox: S,
        states: T,
        metrics: M,
        extensions: LoadedExtensions<S::Module, C>,
        commit: CommitId,
    ) -> Self {
        let subscriptions = subscriptions(&extensions);
        let (budget, limits) = (RequestBudget::STANDARD, InvocationLimits::STANDARD);
        let sent = subscriptions.handlers(EventName::ResponseSent).len();
        Self {
            shares: [
                budget.share(subscriptions.request_handlers(), &limits),
                budget.share(sent, &limits),
            ],
            sandbox,
            states,
            metrics,
            extensions,
            subscriptions,
            began: Instant::now(),
            commit,
        }
    }

    /// The sandbox that it runs extensions in.
    pub const fn sandbox(&self) -> &S {
        &self.sandbox
    }

    /// Where it counts.
    pub const fn metrics(&self) -> &M {
        &self.metrics
    }

    /// The extensions that it dispatches to.
    pub const fn extensions(&self) -> &LoadedExtensions<S::Module, C> {
        &self.extensions
    }

    /// Who subscribes to what.
    pub const fn subscriptions(&self) -> &Subscriptions {
        &self.subscriptions
    }

    /// Dispatches `system.started`.
    pub fn started(&self) {
        self.system(&Event::started(&self.commit));
    }

    /// Dispatches `system.stopping`.
    pub fn stopping(&self) {
        self.system(&Event::stopping(&self.commit));
    }

    /// Dispatches `event` of the system, each handler with the limits of an invocation.
    fn system(&self, event: &Event) {
        let limits = InvocationLimits::STANDARD;
        self.dispatch(event, (limits.work, limits.time));
    }

    /// Runs the handlers of `event`, each with `share`.
    fn dispatch(&self, event: &Event, (work, time): (u64, Duration)) {
        let ports = InvokePorts {
            sandbox: &self.sandbox,
            states: &self.states,
            metrics: &self.metrics,
        };
        let loaded = &self.extensions.loaded;
        let name = event.name().as_str();
        let handlers = self.subscriptions.handlers(event.name());
        if handlers.is_empty() {
            return;
        }
        let extensions = handlers.iter().filter_map(|id| {
            let found = loaded.binary_search_by(|one| one.id().cmp(id));
            found.ok().and_then(|at| loaded.get(at))
        });
        let span = tracing::info_span!(
            "whisper.extension.dispatch",
            event = name,
            handlers = handlers.len()
        );
        let started = Instant::now();
        span.in_scope(|| {
            for extension in extensions {
                let call = Call::event(event.clone(), work, time);
                let outcome = match invoke(&ports, extension, &call, self.began.elapsed()) {
                    Invoked::Completed => "completed",
                    Invoked::Failed(_) => "failed",
                    Invoked::Quarantined { .. } => "quarantined",
                    Invoked::Busy => "busy",
                };
                if matches!(outcome, "quarantined" | "busy") {
                    tracing::debug!(
                        extension = %extension.id(),
                        event = name,
                        outcome,
                        "a handler was skipped"
                    );
                }
                let labels = [Label::new("event", name), Label::new("outcome", outcome)];
                self.metrics.add(&EXTENSION_HANDLED, 1, &labels);
            }
        });
        let took = started.elapsed().as_secs_f64();
        let labels = [Label::new("event", name)];
        self.metrics
            .record(&EXTENSION_DISPATCH_DURATION, took, &labels);
    }

    /// Whether anyone subscribes to `event`.
    fn heard(&self, event: EventName) -> bool {
        !self.subscriptions.handlers(event).is_empty()
    }
}

impl<S, T, M, C> RequestPhases for EventBus<S, T, M, C>
where
    S: Sandbox + 'static,
    T: ExtensionStates + 'static,
    M: Metrics + Send + Sync + 'static,
    C: Send + Sync + 'static,
{
    type State = RequestEvents;

    fn observed(&self, facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> Self::State {
        let events = [EventName::RequestReceived, EventName::ContentResolved];
        if !events.iter().any(|event| self.heard(*event)) {
            return RequestEvents::default();
        }
        let (request, item) = facts();
        let received = self.heard(EventName::RequestReceived).then(|| {
            Event::request(
                &request.method,
                &request.path,
                request.query.as_deref(),
                &pairs(&request.headers),
            )
        });
        let resolved = item
            .filter(|_| self.heard(EventName::ContentResolved))
            .map(|item| Event::content(&item.kind, &item.address));
        RequestEvents([received, resolved].into_iter().flatten().collect())
    }

    fn proposing(&self, state: &mut Self::State) {
        let [share, _] = self.shares;
        for event in &state.0 {
            self.dispatch(event, share);
        }
    }

    fn answering(&self, _: &mut Self::State, answer: impl FnOnce() -> AnswerFacts) {
        if self.heard(EventName::ResponseAnswering) {
            let answer = answer();
            let [share, _] = self.shares;
            let event = Event::answering(answer.status, &pairs(&answer.headers));
            self.dispatch(&event, share);
        }
    }

    fn applying(&self, _: &mut Self::State) {
        // Nothing is applied in this version: handlers only observe (research R6).
    }

    fn closing(&self) {
        self.stopping();
    }

    fn finalizes(&self) -> bool {
        self.heard(EventName::ResponseSent)
    }

    fn finalizing(&self, _: Self::State, sent: SentFacts) {
        if !self.heard(EventName::ResponseSent) {
            return;
        }
        let milliseconds = u64::try_from(sent.time.as_millis()).unwrap_or(u64::MAX);
        let event = Event::sent(sent.status, sent.bytes, sent.complete, milliseconds);
        let [_, share] = self.shares;
        self.dispatch(&event, share);
    }
}
