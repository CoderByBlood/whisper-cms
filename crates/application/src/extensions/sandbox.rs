//! The ports that run extensions, and that remember how they did
//! (specs/021-extension-sandbox-host/contracts/library-api.md).

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use domain::endpoint::EndpointAnswerLimits;
use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, EventName, Health, HostCall, InvocationLimits,
    Phase, Voice,
};
use domain::plugin_event::{EmitRefusal, PluginEvent};
use domain::policy::ExtensionId;
use domain::proposal::ProposalRefusal;
use domain::service::CallRefusal;
use domain::theme::LookupProblem;

use super::outbound::HandlerPlace;
use crate::shared::Shared;

/// Why a module cannot be run.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the engine does not accept the module: {reason}")]
pub struct SandboxError {
    /// The engine's explanation, which may quote names from the module.
    pub reason: String,
}

/// How much a line of an extension matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineLevel {
    /// For the extension's developers.
    Debug,
    /// What happens.
    Info,
    /// What should be looked at.
    Warning,
    /// What went wrong.
    Error,
}

/// A line that an extension wrote to the log. It is as the extension made it, except that it may
/// have been cut: nothing in it is to be trusted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    /// How much it matters.
    pub level: LineLevel,
    /// What it says.
    pub text: String,
}

/// What the handler of an endpoint answered (specs/027-plugin-endpoints). It is as the extension made
/// it, but of a head or a content that is larger than [`EndpointAnswerLimits`] says only one byte more
/// is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// Its head, which is to be JSON.
    pub head: Vec<u8>,
    /// Its content.
    pub content: Vec<u8>,
}

impl Reply {
    /// The most bytes that are kept of a head, and of a content.
    pub const KEPT: [usize; 2] = [
        EndpointAnswerLimits::HEAD + 1,
        EndpointAnswerLimits::CONTENT + 1,
    ];
}

/// The time that an invocation took.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    /// That in which a processor worked on it.
    pub processor: Duration,
    /// That by the clock, the wait for a place included and that for services aside.
    pub clock: Duration,
}

/// It is only measured: invocations that did the same are the same, however long each took.
impl PartialEq for Spent {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Spent {}

/// What came of running an extension once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// How it ended.
    pub ending: Ending,
    /// The units of work that it did, those of the host for it included.
    pub work: u64,
    /// The time that it took.
    pub spent: Spent,
    /// The lines that it wrote, also those before it failed.
    pub lines: Vec<LogLine>,
    /// How many more it wanted to write than it may.
    pub lines_left_out: u64,
    /// How often it was denied each capability.
    pub denied: BTreeMap<Capability, u64>,
    /// How often it made each call that its phase does not allow (specs/022-event-bus-phases R6).
    pub out_of_phase: BTreeMap<HostCall, u64>,
    /// How often a proposal was refused for each reason (specs/026-plugin-response-proposals).
    pub refused: BTreeMap<ProposalRefusal, u64>,
    /// How often an event that it emitted was refused for each reason (specs/081-plugin-events).
    pub not_emitted: BTreeMap<EmitRefusal, u64>,
    /// How often a call to a service was refused for each reason that is none of the phase or of a
    /// capability (specs/028-outbound-network).
    pub not_called: BTreeMap<CallRefusal, u64>,
    /// What a theme's handler answered last, if it answered (specs/025-theme-runtime). It is as the
    /// extension made it, but of one that is larger than
    /// [`AnswerLimits::BYTES`](domain::theme::AnswerLimits::BYTES) only one byte more is kept.
    pub answer: Option<Vec<u8>>,
    /// What the handler of an endpoint answered last, if it answered.
    pub reply: Option<Reply>,
}

impl Invocation {
    /// One that ended as `ending` and did nothing.
    #[must_use]
    pub const fn ended(ending: Ending) -> Self {
        Self {
            ending,
            work: 0,
            spent: Spent {
                processor: Duration::ZERO,
                clock: Duration::ZERO,
            },
            lines: Vec::new(),
            lines_left_out: 0,
            denied: BTreeMap::new(),
            out_of_phase: BTreeMap::new(),
            refused: BTreeMap::new(),
            not_emitted: BTreeMap::new(),
            not_called: BTreeMap::new(),
            answer: None,
            reply: None,
        }
    }
}

/// Why a lookup of a theme's handler has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LookupRefusal {
    /// The call has asked as much as it may.
    #[error("the call has asked for as much content as it may")]
    Enough,
    /// It searches for words on a site without a search.
    #[error("the site has no search")]
    NoSearch,
    /// Too many others are searching.
    #[error("too many searches run at the same time")]
    Busy,
    /// It is no lookup, which ends the call.
    #[error(transparent)]
    Bad(#[from] LookupProblem),
}

/// What the handler of a route can ask while it runs (specs/025-theme-runtime
/// contracts/host-interface.md), and what takes the proposals of the handler of an event
/// (specs/026-plugin-response-proposals contracts/host-interface.md) and the events that it emits
/// (specs/081-plugin-events contracts/host-interface.md), and what the handler of an endpoint gets
/// (specs/027-plugin-endpoints contracts/host-interface.md), and what takes the calls to services
/// (specs/028-outbound-network contracts/host-interface.md). It lives as long as one
/// invocation. What an implementation does not say has no answer.
pub trait Surroundings {
    /// How long the invocation may take by the clock, if the limits of one allow as much: what is left for
    /// it of the time of a request.
    fn clock(&self) -> Duration {
        Duration::MAX
    }

    /// The answer to `lookup`, as JSON. It has nothing that visitors do not see.
    ///
    /// # Errors
    ///
    /// [`LookupRefusal::Enough`] after
    /// [`LookupLimits::LOOKUPS`](domain::theme::LookupLimits::LOOKUPS) answers, or when the bodies
    /// given would be too large together; [`LookupRefusal::NoSearch`] and [`LookupRefusal::Busy`] for a
    /// lookup by words; and [`LookupRefusal::Bad`].
    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        let _ = lookup;
        Err(LookupRefusal::Enough)
    }

    /// The versioned address of the asset `name`, a path below `assets/`, if the theme has it.
    fn asset(&self, name: &str) -> Option<&str> {
        let _ = name;
        None
    }

    /// The message that came with the request to an endpoint, byte for byte. Any other call has none.
    fn message(&self) -> &[u8] {
        &[]
    }

    /// Checks and keeps `proposal`, which was made by `call`: JSON that nothing is known of.
    ///
    /// # Errors
    ///
    /// Why it is refused. Where no page is to be made it is always too late.
    fn propose(&mut self, call: HostCall, proposal: &[u8]) -> Result<(), ProposalRefusal> {
        let _ = (call, proposal);
        Err(ProposalRefusal::TooLate)
    }

    /// Checks and keeps `event`, which was emitted: JSON that nothing is known of.
    ///
    /// # Errors
    ///
    /// Why it is refused. Where nothing is declared, no event is.
    fn emit(&mut self, event: &[u8]) -> Result<(), EmitRefusal> {
        let _ = event;
        Err(EmitRefusal::NotDeclared)
    }

    /// Checks a call to a service with `head`, JSON that nothing is known of, and `message`, and
    /// keeps it. It is made only if the invocation comes to its end.
    ///
    /// # Errors
    ///
    /// Why it is refused. Where nothing is granted, no service is.
    fn call_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let _ = (head, message);
        Err(CallRefusal::Service)
    }

    /// Checks a call to a service as [`Self::call_service`] does, for which the handler waits, and keeps
    /// it for [`Self::waited`], which the sandbox calls next.
    ///
    /// # Errors
    ///
    /// Why it is refused. The handler then goes on at once.
    fn wait_for_service(&mut self, head: &[u8], message: &[u8]) -> Result<(), CallRefusal> {
        let _ = (head, message);
        Err(CallRefusal::Service)
    }

    /// Makes the call that was kept, while the handler is stopped and is without its `place` in the
    /// sandbox. Gives whether it may go on: not if no place was free again in time, and then it has
    /// none.
    fn waited(&mut self, place: &mut impl HandlerPlace) -> bool {
        let _ = place;
        true
    }

    /// The outcome of a call to a service that is handled, as JSON, or that of the last one that was
    /// waited for. It is empty if there is none.
    #[expect(
        clippy::unnecessary_literal_bound,
        reason = "implementations lend a text of their own"
    )]
    fn outcome(&self) -> &str {
        ""
    }

    /// The content of the answer in [`Self::outcome`], byte for byte.
    fn content(&self) -> &[u8] {
        &[]
    }
}

/// The surroundings of a call that asks for nothing and proposes nothing: they have nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoSurroundings;

impl Surroundings for NoSurroundings {}

/// A request that a route of a theme answers, as its handler gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteCall {
    /// The number of the route, from 0.
    pub number: usize,
    /// The request, as JSON.
    pub request: String,
    /// What was found at its address, as JSON.
    pub found: String,
}

/// A request to an endpoint of a plugin, as its handler gets it. Its message is in the
/// [`Surroundings`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointCall {
    /// The number of the endpoint, from 0 in the order of the names in the manifest.
    pub number: usize,
    /// The request, as JSON.
    pub request: String,
}

/// The outcome of a call to a service, as the handler of its plugin gets it. Its text and content are in
/// the [`Surroundings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutcomeCall {
    /// The number of the service, from 0 in the order of the names in the manifest.
    pub number: usize,
    /// The bytes of [`Surroundings::outcome`].
    pub length: usize,
}

/// What was handled when a plugin emitted an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum During {
    /// An event of WhisperCMS.
    Event(EventName),
    /// A request to an endpoint (specs/027-plugin-endpoints).
    Endpoint,
    /// The outcome of a call to a service (specs/028-outbound-network research R3).
    Outcome {
        /// Whether a request of a visitor caused the first call of its chain.
        of_a_request: bool,
    },
}

impl From<EventName> for During {
    fn from(event: EventName) -> Self {
        Self::Event(event)
    }
}

impl During {
    /// The phase in which it is handled.
    #[must_use]
    pub const fn phase(self) -> Phase {
        match self {
            Self::Event(event) => event.phase(),
            Self::Endpoint => Phase::Endpoint,
            Self::Outcome { .. } => Phase::Outcome,
        }
    }

    /// Whether it says something about the request of a visitor.
    #[must_use]
    pub fn of_a_request(self) -> bool {
        match self {
            Self::Event(event) => event.of_a_request(),
            Self::Endpoint => true,
            Self::Outcome { of_a_request } => of_a_request,
        }
    }

    /// Its name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Event(event) => event.as_str(),
            Self::Endpoint => "endpoint",
            Self::Outcome { .. } => "outcome",
        }
    }
}

/// An event that a handler gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Occurrence {
    /// One of WhisperCMS.
    Host(Event),
    /// One of another plugin (specs/081-plugin-events).
    Plugin {
        /// The event.
        event: PluginEvent,
        /// What the handler that emitted it handles.
        during: During,
    },
}

impl Occurrence {
    /// The event of WhisperCMS that is handled, or what was handled when this one was emitted.
    #[must_use]
    pub const fn during(&self) -> During {
        match self {
            Self::Host(event) => During::Event(event.name()),
            Self::Plugin { during, .. } => *during,
        }
    }

    /// The number that the handler gets.
    #[must_use]
    pub const fn number(&self) -> i32 {
        match self {
            Self::Host(event) => event.name().number(),
            Self::Plugin { .. } => PluginEvent::NUMBER,
        }
    }

    /// Its data, which `whispercms:events` `read` gives.
    #[must_use]
    pub fn data(&self) -> &str {
        match self {
            Self::Host(event) => event.data(),
            Self::Plugin { event, .. } => event.data(),
        }
    }
}

/// What to run of a module, and how much it may take (specs/022-event-bus-phases research R8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The function that is called.
    pub entry: EntryPoint,
    /// The event that it handles, which `whispercms:events` `read` gives.
    pub event: Option<Occurrence>,
    /// The request that it answers, which `whispercms:theme` `request` and `found` give.
    pub route: Option<RouteCall>,
    /// The request to an endpoint that it answers, which `whispercms:endpoint` `request` gives.
    pub endpoint: Option<EndpointCall>,
    /// The outcome that it handles, which `whispercms:services` `outcome` gives.
    pub outcome: Option<OutcomeCall>,
    /// The most units of work that it may do, if the limits of an invocation allow as many.
    pub work: u64,
    /// The most processor time that it may use, if the limits of an invocation allow as much.
    pub time: Duration,
}

impl Call {
    /// The start of an extension, with `limits`.
    #[must_use]
    pub const fn start(limits: &InvocationLimits) -> Self {
        Self {
            entry: EntryPoint::Start,
            event: None,
            route: None,
            endpoint: None,
            outcome: None,
            work: limits.work,
            time: limits.time,
        }
    }

    /// The handling of `event`, with at most `work` and `time`.
    #[must_use]
    pub const fn event(event: Event, work: u64, time: Duration) -> Self {
        Self::of(Occurrence::Host(event), work, time)
    }

    /// The handling of `event` of another plugin, which was emitted `during` something, with at
    /// most `work` and `time`.
    #[must_use]
    pub fn plugin_event(
        event: PluginEvent,
        during: impl Into<During>,
        work: u64,
        time: Duration,
    ) -> Self {
        let during = during.into();
        Self::of(Occurrence::Plugin { event, during }, work, time)
    }

    const fn of(event: Occurrence, work: u64, time: Duration) -> Self {
        Self {
            entry: EntryPoint::Event,
            event: Some(event),
            route: None,
            endpoint: None,
            outcome: None,
            work,
            time,
        }
    }

    /// The answering of `route`, with `limits`.
    #[must_use]
    pub const fn route(route: RouteCall, limits: &InvocationLimits) -> Self {
        Self {
            entry: EntryPoint::Route,
            event: None,
            route: Some(route),
            endpoint: None,
            outcome: None,
            work: limits.work,
            time: limits.time,
        }
    }

    /// The answering of `endpoint`, with `limits`.
    #[must_use]
    pub const fn endpoint(endpoint: EndpointCall, limits: &InvocationLimits) -> Self {
        Self {
            entry: EntryPoint::Endpoint,
            event: None,
            route: None,
            endpoint: Some(endpoint),
            outcome: None,
            work: limits.work,
            time: limits.time,
        }
    }

    /// The handling of `outcome`, with `limits`.
    #[must_use]
    pub const fn outcome(outcome: OutcomeCall, limits: &InvocationLimits) -> Self {
        Self {
            entry: EntryPoint::Outcome,
            event: None,
            route: None,
            endpoint: None,
            outcome: Some(outcome),
            work: limits.work,
            time: limits.time,
        }
    }

    /// The phase in which it runs, which says what it may call.
    #[must_use]
    pub fn phase(&self) -> Phase {
        let otherwise = match self.entry {
            EntryPoint::Start | EntryPoint::Event => Phase::Start,
            EntryPoint::Route => Phase::Answer,
            EntryPoint::Endpoint => Phase::Endpoint,
            EntryPoint::Outcome => Phase::Outcome,
        };
        self.event
            .as_ref()
            .map_or(otherwise, |event| event.during().phase())
    }

    /// Whether it may make `call`: what its phase allows, but what handles an event of a plugin may
    /// not emit another (specs/081-plugin-events research R5), and at an endpoint and in an outcome may
    /// only read its event, write to the log, and call services that nobody waits for
    /// (specs/027-plugin-endpoints research R7), and at an endpoint look for published content
    /// (specs/038-sitemaps-discovery research R6). When the answer is ready, no service is called any more
    /// (specs/028-outbound-network research R3).
    #[must_use]
    pub fn allows(&self, call: HostCall) -> bool {
        let answering = During::Event(EventName::ResponseAnswering);
        let during = self.event.as_ref().map(Occurrence::during);
        if call == HostCall::ServiceCall && during == Some(answering) {
            return false;
        }
        let looks = matches!(call, HostCall::ContentFind | HostCall::ContentRead);
        if looks && during == Some(During::Endpoint) {
            return true;
        }
        match &self.event {
            Some(Occurrence::Plugin {
                during: During::Endpoint | During::Outcome { .. },
                ..
            }) => matches!(
                call,
                HostCall::EventsRead
                    | HostCall::LogWrite
                    | HostCall::ServiceCall
                    | HostCall::SettingsRead
            ),
            Some(Occurrence::Plugin { .. }) => {
                self.phase().allows(call) && call != HostCall::EventsEmit
            }
            _ => self.phase().allows(call),
        }
    }

    /// The number of the event, of the route, of the endpoint, or of the service, and the length of the
    /// event's, the request's, or the outcome's data, which the entry point gets. The start gets nothing.
    #[must_use]
    pub fn arguments(&self) -> Option<(i32, i32)> {
        let small = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
        let event = self.event.as_ref();
        event
            .map(|event| (event.number(), small(event.data().len())))
            .or_else(|| {
                let route = self.route.as_ref();
                route.map(|route| (small(route.number), small(route.request.len())))
            })
            .or_else(|| {
                let endpoint = self.endpoint.as_ref();
                endpoint.map(|one| (small(one.number), small(one.request.len())))
            })
            .or_else(|| {
                let outcome = self.outcome.as_ref();
                outcome.map(|one| (small(one.number), small(one.length)))
            })
    }
}

/// Runs modules, each invocation in an instance of its own, which reaches nothing but what its
/// capabilities allow. Every invocation is kept within
/// [`InvocationLimits`](domain::extension::InvocationLimits).
pub trait Sandbox: Send + Sync {
    /// A module that is ready to run. Dropping it gives everything back that it took.
    type Module: Send + Sync;

    /// Makes `module`, which passed the check of packages, ready to run. Runs nothing of it.
    ///
    /// # Errors
    ///
    /// [`SandboxError`] when the engine does not accept it.
    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError>;

    /// Runs `call` of `module` once, in a new instance that is gone afterwards, with the
    /// capabilities of `access`, and within the work and time of `call` and the limits of an
    /// invocation. A module without that entry point is only made an instance of. A call to the
    /// host that the phase of `call` does not allow returns `-1` and is counted. What it asks while
    /// it runs, `surroundings` answer.
    ///
    /// Never panics and never waits for anything but a free place, within the limit of time. The
    /// same module, call, access, and surroundings give the same result on every platform, unless the time ran
    /// out or there was no place. Writes nothing to the log: the caller gets the lines.
    fn run(
        &self,
        module: &Self::Module,
        call: &Call,
        access: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation;
}

/// What a server remembers about one extension while it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionState {
    /// Whether it may be invoked.
    pub health: Health,
    /// How much of it got into the log.
    pub voice: Voice,
}

/// A sandbox that is lent.
impl<S: Sandbox> Sandbox for &S {
    type Module = S::Module;

    fn prepare(&self, module: &[u8]) -> Result<Self::Module, SandboxError> {
        S::prepare(self, module)
    }

    fn run(
        &self,
        module: &Self::Module,
        call: &Call,
        access: &Access,
        surroundings: &mut impl Surroundings,
    ) -> Invocation {
        S::run(self, module, call, access, surroundings)
    }
}

/// Remembers the state of each extension while the server runs, and no longer.
pub trait ExtensionStates: Send + Sync {
    /// What keeps something else that several threads change, for as long.
    type Shared<V: Send + fmt::Debug + 'static>: Shared<V>;

    /// Applies `change` to the state of `extension`, and gives what it gives. No other change of
    /// this extension's state comes between. An extension that was never changed has
    /// [`ExtensionState::default`].
    ///
    /// `change` must not call `update`.
    fn update<T>(
        &self,
        extension: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T;
}

/// States that are lent.
impl<S: ExtensionStates> ExtensionStates for &S {
    type Shared<V: Send + fmt::Debug + 'static> = S::Shared<V>;

    fn update<T>(
        &self,
        extension: &ExtensionId,
        change: impl FnOnce(ExtensionState) -> (ExtensionState, T),
    ) -> T {
        S::update(self, extension, change)
    }
}
