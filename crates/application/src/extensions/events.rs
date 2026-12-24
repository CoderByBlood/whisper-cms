//! Dispatching events to the extensions that subscribe to them, and the phases of a request
//! (specs/022-event-bus-phases research R7 to R10).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use domain::extension::{
    Capability, Ending, Event, EventName, HostCall, InvocationLimits, RequestBudget, Subscriptions,
};
use domain::plugin_event::PluginEventName;
use domain::policy::ExtensionId;
use domain::proposal::Detour;
use domain::repository::CommitId;

use super::emitting::{Emitted, Plan};
use super::endpoints::{self, EndpointAsked, EndpointOutcome, Registered, WithMessage};
use super::invoke::tell_too_little;
use super::matching::{Unfit, settle};
use super::{
    Call, During, ExtensionStates, Invocation, InvokePorts, Judged, LoadedExtension,
    LoadedExtensions, Sandbox, invoke_judged,
};
use crate::configuration::walk::shown_up_to;
use crate::proposals::{
    Collected, Collector, InsertionMarkup, KeptSnippets, Made, Proposing, RequestTrace,
};
use crate::serving::FoundItem;
use crate::telemetry::catalogue::{
    EVENTS_EMITTED, EXTENSION_DISPATCH_DURATION, EXTENSION_HANDLED, PROPOSALS,
};
use crate::telemetry::{Label, Metrics};

/// The subscriptions of `extensions`: the events that each lists in its manifest, without those of
/// requests when it is not granted what they need, and the events of other plugins that fit.
#[must_use]
pub fn subscriptions<L, C>(extensions: &LoadedExtensions<L, C>) -> Subscriptions {
    let unfit = plugin_events_left_out(extensions);
    let listens: Vec<_> = extensions
        .loaded
        .iter()
        .map(|one| {
            let fits = |event: &PluginEventName| {
                let mut unfit = unfit.iter();
                !unfit.any(|left| left.subscriber == *one.id() && left.event == *event)
            };
            let mut listens = one.package.manifest().listens.clone();
            listens.retain(|event, _| fits(event));
            (one.id(), listens, observes(one))
        })
        .collect();
    let events: Vec<_> = extensions
        .loaded
        .iter()
        .map(|one| (one.id(), received(one)))
        .collect();
    Subscriptions::new(
        &extensions.order,
        events.iter().map(|(id, events)| (*id, events)),
    )
    .with_plugin_events(
        &extensions.order,
        listens
            .iter()
            .map(|(id, listens, observes)| (*id, listens, *observes)),
    )
}

/// Whether `extension` may be told of visitors' requests.
fn observes<L, C>(extension: &LoadedExtension<L, C>) -> bool {
    let granted = extension.access.granted();
    granted.contains(&Capability::ObserveRequests)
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

/// The subscriptions of `extensions` to events of other plugins that do not fit, and that those who
/// have them can do without (specs/081-plugin-events FR-006).
#[must_use]
pub fn plugin_events_left_out<L, C>(extensions: &LoadedExtensions<L, C>) -> Vec<Unfit> {
    let loaded = extensions.loaded.iter();
    settle(loaded.map(|one| one.package.manifest())).unfit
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

/// Headers that show who develops a plugin or a theme what became of a request. There are none
/// outside development mode.
pub type TraceHeaders = Vec<(&'static str, String)>;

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
/// use application::extensions::{
///     AnswerFacts, EndpointAsked, EndpointOutcome, Registered, RequestFacts, RequestPhases,
///     SentFacts, TraceHeaders,
/// };
/// use application::proposals::Made;
/// use application::serving::FoundItem;
/// use domain::proposal::Detour;
///
/// #[derive(Default)]
/// struct Counted(Registered);
///
/// impl RequestPhases for Counted {
///     type State = u8;
///     fn observed(&self, _: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> u8 {
///         1
///     }
///     fn proposing(&self, state: &mut u8) -> Option<Detour> {
///         *state += 1;
///         None
///     }
///     fn endpoints(&self) -> &Registered {
///         &self.0
///     }
///     fn serving(&self, _: &mut u8, _: EndpointAsked) -> EndpointOutcome {
///         EndpointOutcome::Busy
///     }
///     fn answering(&self, state: &mut u8, _: impl FnOnce() -> AnswerFacts) {
///         *state += 1;
///     }
///     fn applying(&self, state: &mut u8, _: Made<'_>) -> TraceHeaders {
///         *state += 1;
///         Vec::new()
///     }
///     fn finalizes(&self) -> bool {
///         false
///     }
///     fn finalizing(&self, state: u8, _: SentFacts) {
///         assert_eq!(state, 4);
///     }
/// }
///
/// let phases = Counted::default();
/// let sent = SentFacts { status: 200, bytes: 0, complete: true, time: Default::default() };
/// let observed = phases.observe(|| unreachable!("not asked for"));
/// let (proposed, detour) = phases.propose(observed);
/// let (answered, page) = phases.answer(proposed, || "page", |_| unreachable!("nor this"));
/// let (applied, trace) = phases.apply(answered, Made::Other);
/// phases.finalize(applied, sent);
/// assert_eq!((page, detour, trace), ("page", None, vec![]));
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
/// # use application::proposals::Made;
/// fn skipping<P: RequestPhases>(phases: &P) {
///     let observed = phases.observe(|| unreachable!("not asked for"));
///     let (proposed, _) = phases.propose(observed);
///     let applied = phases.apply(proposed, Made::Other);
/// }
/// ```
///
/// nor either of them by a request to an endpoint, whose handler runs between them
/// (specs/027-plugin-endpoints research R7),
///
/// ```compile_fail,E0308
/// # use application::extensions::{AnswerFacts, EndpointAsked, EndpointOutcome, RequestPhases};
/// # type Facts = fn(&EndpointOutcome) -> AnswerFacts;
/// fn skipping<P: RequestPhases>(phases: &P, asked: EndpointAsked, facts: Facts) {
///     let observed = phases.observe(|| unreachable!("not asked for"));
///     let answered = phases.endpoint(observed, asked, |outcome| outcome, facts);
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

    /// Runs the handlers that see the request before it is answered. Gives what the visitor gets
    /// instead of the page, if they proposed such and the theme accepts it.
    fn proposing(&self, state: &mut Self::State) -> Option<Detour>;

    /// The endpoints that are registered, which do not change.
    fn endpoints(&self) -> &Registered;

    /// Runs the handler of the endpoint that was `asked`, and tells of the events that it emitted.
    fn serving(&self, state: &mut Self::State, asked: EndpointAsked) -> EndpointOutcome;

    /// Runs the handlers that see the answer before it is sent, which `answer` gives if it is
    /// needed.
    fn answering(&self, state: &mut Self::State, answer: impl FnOnce() -> AnswerFacts);

    /// Applies what was proposed to the answer, which was `made`, before anything of it is sent.
    /// Gives the headers to send that show what became of the request.
    fn applying(&self, state: &mut Self::State, made: Made<'_>) -> TraceHeaders;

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

    /// The phase `propose`, after `observe`. Gives also what is answered instead of the page.
    fn propose(&self, observed: Observed<Self::State>) -> (Proposed<Self::State>, Option<Detour>) {
        let Observed(mut state) = observed;
        let detour = self.proposing(&mut state);
        (Proposed(state), detour)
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

    /// The phase `endpoint`, after `propose`, in the place of `answer`: the endpoint that was `asked`
    /// answers, `make` makes of it what is sent, which `facts` tells of.
    fn endpoint<R>(
        &self,
        proposed: Proposed<Self::State>,
        asked: EndpointAsked,
        make: impl FnOnce(EndpointOutcome) -> R,
        facts: impl FnOnce(&R) -> AnswerFacts,
    ) -> (Answered<Self::State>, R) {
        let Proposed(mut state) = proposed;
        let answer = make(self.serving(&mut state, asked));
        self.answering(&mut state, || facts(&answer));
        (Answered(state), answer)
    }

    /// The phase `apply`, after `answer` or `endpoint`, with what was `made`. A page is as it is sent
    /// afterwards.
    fn apply(
        &self,
        answered: Answered<Self::State>,
        made: Made<'_>,
    ) -> (Applied<Self::State>, TraceHeaders) {
        let Answered(mut state) = answered;
        let trace = self.applying(&mut state, made);
        (Applied(state), trace)
    }

    /// The phase `finalize`, after `apply`, when the answer was sent.
    fn finalize(&self, applied: Applied<Self::State>, sent: SentFacts) {
        let Applied(state) = applied;
        self.finalizing(state, sent);
    }
}

/// What the bus keeps of one request. Only the bus reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestEvents {
    /// The events to be dispatched before it is answered, in their order.
    events: Vec<Event>,
    /// The path that was asked for, if a plugin may propose something.
    path: String,
    /// What plugins proposed.
    collected: Collected,
    /// What a developer is shown, in development mode.
    trace: Option<RequestTrace>,
}

/// Where the proposals of the handlers of an event go.
struct Hearing<'a> {
    path: &'a str,
    /// Whether the page is made.
    made: bool,
    collected: &'a mut Collected,
    trace: Option<&'a mut RequestTrace>,
}

/// An event as the bus tells of it, whether of WhisperCMS or of a plugin.
#[derive(Clone, Copy)]
struct Told<'a> {
    /// Its full name.
    name: &'a str,
    /// Its label in metrics: `plugin` for every event of a plugin, so that no plugin can make them
    /// grow.
    label: &'static str,
}

/// What a developer is told, in the place of an event, when an endpoint is asked.
const ENDPOINT: Told<'static> = Told {
    name: "endpoint",
    label: "endpoint",
};

/// The most characters of the reason of a failure that are shown.
const REASON: usize = 300;

/// The label of the events of plugins.
const OF_A_PLUGIN: &str = "plugin";

/// One call of an extension.
struct Calling<'a, S> {
    /// Runs it.
    sandbox: &'a S,
    call: &'a Call,
    /// The message that came with a request to an endpoint.
    message: &'a [u8],
}

/// How what was `judged` is counted and told.
const fn outcome<R>(judged: &Judged<R>) -> &'static str {
    match judged {
        Judged::Done(_) => "completed",
        Judged::Failed(Ending::UsedUp) => "used-up",
        Judged::Failed(_) => "failed",
        Judged::Quarantined { .. } => "quarantined",
        Judged::Busy => "busy",
    }
}

/// `headers` as events take them.
fn pairs(headers: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
    headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_slice()))
        .collect()
}

/// Dispatches events to the extensions that subscribe to them: each handler in the order of the
/// extensions' names, with its share of the budget. `C` is the compiled templates of a theme, which
/// the bus keeps with its extension for as long as it runs; `X` and `K` are what [`Proposing`] needs.
#[derive(Debug)]
pub struct EventBus<S: Sandbox, T, M, X, K, C = ()> {
    sandbox: S,
    /// Runs the handlers of endpoints, so that these and those of events never wait for each other.
    serving: Option<S>,
    registered: Registered,
    states: T,
    metrics: M,
    extensions: LoadedExtensions<S::Module, C>,
    subscriptions: Subscriptions,
    /// The share of each handler of the events before an answer, and of `response.sent`.
    shares: [(u64, Duration); 2],
    began: Instant,
    /// The served commit, which the system events carry.
    commit: CommitId,
    proposing: Proposing<X, K>,
    /// Whether a handler of a request may propose anything.
    proposes: bool,
}

impl<S, T, M, X, K, C> EventBus<S, T, M, X, K, C>
where
    S: Sandbox,
    T: ExtensionStates,
    M: Metrics,
    X: InsertionMarkup,
    K: KeptSnippets,
{
    /// A bus for `extensions` of the served `commit`, which runs them in `sandbox`, remembers how
    /// they do in `states`, and counts in `metrics`. What they propose is checked and judged as
    /// `proposing` says.
    pub fn new(
        sandbox: S,
        states: T,
        metrics: M,
        extensions: LoadedExtensions<S::Module, C>,
        commit: CommitId,
        proposing: Proposing<X, K>,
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
            serving: None,
            registered: Registered::default(),
            states,
            metrics,
            proposes: extensions.loaded.iter().any(proposes),
            extensions,
            subscriptions,
            began: Instant::now(),
            commit,
            proposing,
        }
    }

    /// The same, which also asks the endpoints that are `registered`, in a `sandbox` of their own.
    #[must_use]
    pub fn with_endpoints(self, sandbox: S, registered: Registered) -> Self {
        Self {
            serving: Some(sandbox),
            registered,
            ..self
        }
    }

    /// The sandbox that it runs extensions in.
    pub const fn sandbox(&self) -> &S {
        &self.sandbox
    }

    /// The sandbox that it asks endpoints in, if any is registered.
    pub const fn endpoint_sandbox(&self) -> Option<&S> {
        self.serving.as_ref()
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
        self.tell(event, (limits.work, limits.time));
    }

    /// Runs the handlers of `event`, which can propose nothing, each with `share`.
    fn tell(&self, event: &Event, share: (u64, Duration)) {
        let mut hearing = Hearing {
            path: "",
            made: true,
            collected: &mut Collected::default(),
            trace: None,
        };
        self.dispatch(event, share, &mut hearing);
    }

    /// Runs the handlers of `event`, each with `share`, and keeps what those propose that come to
    /// their end. Then, and never while one of them runs, tells of the events that they emitted.
    fn dispatch(&self, event: &Event, (work, time): (u64, Duration), hearing: &mut Hearing<'_>) {
        let handlers = self.subscriptions.handlers(event.name());
        if handlers.is_empty() {
            return;
        }
        let name = event.name().as_str();
        let told = Told { name, label: name };
        let call = Call::event(event.clone(), work, time);
        let calls = handlers.iter().map(|id| (id, Cow::Borrowed(&call)));
        let emitted = self.run(told, handlers.len(), calls, hearing);
        for one in &emitted {
            self.send(one, event.name().into(), hearing);
        }
    }

    /// Tells of what was `emitted` `during` something: of each event all who may hear of
    /// it, before the next. What they emit is refused, so there is no second round.
    fn send(&self, emitted: &Emitted<'_>, during: During, hearing: &mut Hearing<'_>) {
        let plan = Plan::of(emitted, during, &self.subscriptions);
        if plan.part.is_none() && plan.calls > 0 {
            let now = self.began.elapsed();
            tell_too_little(&self.states, emitted.emitter, plan.calls, now);
        }
        for sending in &plan.sendings {
            let name = sending.name.to_string();
            let told = Told {
                name: &name,
                label: OF_A_PLUGIN,
            };
            let receivers = &sending.receivers;
            let outcome = match plan.part {
                _ if receivers.is_empty() => "unheard",
                None => {
                    for one in receivers {
                        self.handled(told, "too-little");
                        if let Some(trace) = &mut hearing.trace {
                            let handler = (&one.extension, told.name);
                            trace.add(handler, ("too-little", Duration::ZERO), None);
                        }
                    }
                    "discarded"
                }
                Some((work, time)) => {
                    let calls = receivers.iter().map(|one| {
                        let call = Call::plugin_event(sending.event(one), during, work, time);
                        (&one.extension, Cow::Owned(call))
                    });
                    self.run(told, receivers.len(), calls, hearing);
                    "sent"
                }
            };
            self.emitted(1, outcome);
        }
    }

    /// Makes `calls`, one after the other: `count` handlers of the event that is `told`. Keeps what
    /// those propose that come to their end, and gives what these emitted.
    fn run<'a, 'c>(
        &'a self,
        told: Told<'_>,
        count: usize,
        calls: impl Iterator<Item = (&'a ExtensionId, Cow<'c, Call>)>,
        hearing: &mut Hearing<'_>,
    ) -> Vec<Emitted<'a>> {
        let span = tracing::info_span!(
            "whisper.extension.dispatch",
            event = told.name,
            handlers = count
        );
        let started = Instant::now();
        let emitted = span.in_scope(|| {
            calls
                .filter_map(|(id, call)| {
                    let found = self.loaded(id);
                    found.and_then(|found| self.handle(told, found, &call, hearing))
                })
                .collect()
        });
        let took = started.elapsed().as_secs_f64();
        let labels = [Label::new("event", told.label)];
        self.metrics
            .record(&EXTENSION_DISPATCH_DURATION, took, &labels);
        emitted
    }

    /// The extension `id`, and its place among those that are loaded.
    fn loaded(&self, id: &ExtensionId) -> Option<(usize, &LoadedExtension<S::Module, C>)> {
        let loaded = &self.extensions.loaded;
        let at = loaded.binary_search_by(|one| one.id().cmp(id)).ok();
        at.and_then(|at| loaded.get(at).map(|one| (at, one)))
    }

    /// Makes `call` of the `extension` at this place, which handles the event that is `told`. Gives
    /// what it emitted, if it came to its end and emitted anything.
    fn handle<'a>(
        &'a self,
        told: Told<'_>,
        extension: (usize, &'a LoadedExtension<S::Module, C>),
        call: &Call,
        hearing: &mut Hearing<'_>,
    ) -> Option<Emitted<'a>> {
        let calling = Calling {
            sandbox: &self.sandbox,
            call,
            message: &[],
        };
        let (judged, emitted) = self.call(told, extension, &calling, hearing, |_| Ok(()));
        self.handled(told, outcome(&judged));
        emitted
    }

    /// Does what `calling` says with the `extension` at this place, which is `told`, and lets `judge`
    /// make the result. Gives also what it emitted, if it came to its end and emitted anything.
    fn call<'a, R>(
        &'a self,
        told: Told<'_>,
        (at, extension): (usize, &'a LoadedExtension<S::Module, C>),
        calling: &Calling<'_, S>,
        hearing: &mut Hearing<'_>,
        judge: impl FnOnce(&Invocation) -> Result<R, String>,
    ) -> (Judged<R>, Option<Emitted<'a>>) {
        let ports = InvokePorts {
            sandbox: calling.sandbox,
            states: &self.states,
            metrics: &self.metrics,
        };
        let call = calling.call;
        let declared = &extension.package.manifest().emits;
        let sources = extension.access.scripts();
        let (path, made) = (hearing.path, hearing.made);
        let mut collector = Collector::new(&self.proposing, sources, path, made, declared);
        let runs = extension.as_invocable();
        let now = self.began.elapsed();
        // How long a handler took matters for its events, and to a developer.
        let timed = hearing.trace.is_some() || !declared.is_empty();
        let began = timed.then(Instant::now);
        let mut around = WithMessage {
            message: calling.message,
            kept: &mut collector,
        };
        let judge = |result: &_, _: &_| judge(result);
        let (judged, result) = invoke_judged(&ports, &runs, call, &mut around, now, judge);
        let took = began.map_or(Duration::ZERO, |began| began.elapsed());
        let (proposals, events) = collector.into_taken();
        let outcome = outcome(&judged);
        if matches!(outcome, "quarantined" | "busy") {
            skipped(extension.id(), told.name, outcome);
        }
        if let Some(trace) = &mut hearing.trace {
            let handler = (extension.id(), told.name);
            trace.add(handler, (outcome, took), result.as_ref());
        }
        if outcome != "completed" {
            self.emitted(events.len(), "discarded");
            return (judged, None);
        }
        let rank = (self.extensions.order.rank(extension.id()), at);
        hearing.collected.add(rank, extension.id(), proposals);
        let work = result.map_or(0, |result| result.work);
        let emitted = (!events.is_empty()).then(|| Emitted {
            emitter: extension.id(),
            events,
            left: (
                call.work.saturating_sub(work),
                call.time.saturating_sub(took),
            ),
        });
        (judged, emitted)
    }

    /// Counts a handler of the event that is `told`, which ended as `outcome`.
    fn handled(&self, told: Told<'_>, outcome: &'static str) {
        let labels = [
            Label::new("event", told.label),
            Label::new("outcome", outcome),
        ];
        self.metrics.add(&EXTENSION_HANDLED, 1, &labels);
    }

    /// Counts `events` that plugins emitted, and what became of them.
    fn emitted(&self, events: usize, outcome: &'static str) {
        if events > 0 {
            let labels = [Label::new("outcome", outcome)];
            self.metrics.add(&EVENTS_EMITTED, events as u64, &labels);
        }
    }

    /// Where what a developer is shown of a request is kept, if anywhere.
    fn trace(&self) -> Option<RequestTrace> {
        let traces = self.proposing.mode.traces();
        traces.then(RequestTrace::default)
    }

    /// Whether anyone subscribes to `event`.
    fn heard(&self, event: EventName) -> bool {
        !self.subscriptions.handlers(event).is_empty()
    }
}

/// Says that the handler of `event` of `extension` did not run, because of `outcome`.
fn skipped(extension: &ExtensionId, event: &str, outcome: &str) {
    tracing::debug!(%extension, event, outcome, "a handler was skipped");
}

/// Whether `extension` may propose something for the answers that it is told of.
fn proposes<L, C>(extension: &LoadedExtension<L, C>) -> bool {
    let granted = extension.access.granted();
    let listens = &extension.package.manifest().listens;
    granted.contains(&Capability::ProposeResponses)
        && (observes(extension) && !listens.is_empty()
            || received(extension)
                .into_iter()
                .any(|event| event.phase().allows(HostCall::ResponsePropose)))
}

impl<S, T, M, X, K, C> RequestPhases for EventBus<S, T, M, X, K, C>
where
    S: Sandbox + 'static,
    T: ExtensionStates + 'static,
    M: Metrics + Send + Sync + 'static,
    X: InsertionMarkup + Send + Sync + 'static,
    K: KeptSnippets + Send + Sync + 'static,
    C: Send + Sync + 'static,
{
    type State = RequestEvents;

    fn observed(&self, facts: impl FnOnce() -> (RequestFacts, Option<FoundItem>)) -> Self::State {
        let events = [EventName::RequestReceived, EventName::ContentResolved];
        if !self.proposes && !events.iter().any(|event| self.heard(*event)) {
            return RequestEvents {
                trace: self.trace(),
                ..RequestEvents::default()
            };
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
        RequestEvents {
            events: [received, resolved].into_iter().flatten().collect(),
            path: request.path,
            collected: Collected::default(),
            trace: self.trace(),
        }
    }

    fn proposing(&self, state: &mut Self::State) -> Option<Detour> {
        let [share, _] = self.shares;
        for event in &state.events {
            let mut hearing = Hearing {
                path: &state.path,
                made: false,
                collected: &mut state.collected,
                trace: state.trace.as_mut(),
            };
            self.dispatch(event, share, &mut hearing);
        }
        let detour = state.collected.detour(self.proposing.rules.as_ref());
        detour.filter(|_| self.proposing.mode.applies())
    }

    fn endpoints(&self) -> &Registered {
        &self.registered
    }

    fn serving(&self, state: &mut Self::State, asked: EndpointAsked) -> EndpointOutcome {
        let EndpointAsked {
            plugin,
            name,
            call,
            message,
        } = asked;
        let failed = |reason: &str| {
            let reason = shown_up_to(reason, REASON);
            EndpointOutcome::Failed {
                reason: format!("the endpoint `{name}` of {plugin} failed: {reason}"),
            }
        };
        let Some((sandbox, extension)) = self.serving.as_ref().zip(self.loaded(&plugin)) else {
            return failed("it is not registered");
        };
        // It proposes nothing, as its phase does not allow that.
        let mut hearing = Hearing {
            path: "",
            made: true,
            collected: &mut state.collected,
            trace: state.trace.as_mut(),
        };
        let calling = Calling {
            sandbox,
            call: &Call::endpoint(call, &InvocationLimits::STANDARD),
            message: &message,
        };
        let judge = |result: &Invocation| endpoints::answer(result, &self.proposing.base);
        let (judged, emitted) = self.call(ENDPOINT, extension, &calling, &mut hearing, judge);
        if let Some(emitted) = &emitted {
            self.send(emitted, During::Endpoint, &mut hearing);
        }
        match judged {
            Judged::Done(answer) => EndpointOutcome::Answered(answer),
            Judged::Failed(ending) => failed(&ending.to_string()),
            Judged::Quarantined { until } => EndpointOutcome::Quarantined {
                retry: until.saturating_sub(self.began.elapsed()),
            },
            Judged::Busy => EndpointOutcome::Busy,
        }
    }

    fn answering(&self, state: &mut Self::State, answer: impl FnOnce() -> AnswerFacts) {
        if self.heard(EventName::ResponseAnswering) {
            let answer = answer();
            let [share, _] = self.shares;
            let event = Event::answering(answer.status, &pairs(&answer.headers));
            let mut hearing = Hearing {
                path: &state.path,
                made: true,
                collected: &mut state.collected,
                trace: state.trace.as_mut(),
            };
            self.dispatch(&event, share, &mut hearing);
        }
    }

    fn applying(&self, state: &mut Self::State, mut made: Made<'_>) -> TraceHeaders {
        let RequestEvents {
            path,
            collected,
            trace,
            ..
        } = state;
        let shown = |made: &Made<'_>, collected: &Collected| {
            let headers = trace.as_ref().map(|trace| trace.headers(made, collected));
            headers.unwrap_or_default()
        };
        if collected.is_empty() {
            return shown(&made, collected);
        }
        let span = tracing::info_span!("whisper.proposals.apply", applied = tracing::field::Empty);
        span.in_scope(|| {
            let applied = collected.settle(&self.proposing, path, &mut made);
            span.record("applied", applied);
            for (_, proposal, decision) in collected.decided() {
                let kind = Label::new("kind", proposal.kind().as_str());
                let labels = [kind, Label::new("decision", decision.as_str())];
                self.metrics.add(&PROPOSALS, 1, &labels);
            }
        });
        shown(&made, collected)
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
        self.tell(&event, share);
    }
}
