//! The phases of handling a request, what extension code may call in each, and the budget that a
//! request's handlers share (specs/022-event-bus-phases research R6, R8).

use std::time::Duration;

use super::InvocationLimits;

/// When extension code runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    /// `whispercms_start`, once when a server starts.
    Start,
    /// The host gathers a request, resolves it, and works out the answer. No extension code runs.
    Observe,
    /// Handlers of `request.received` and `content.resolved` run.
    Propose,
    /// The theme's handler answers the route, and its answer is checked and rendered. Handlers of
    /// `response.answering` run then, with what *propose* allows
    /// (specs/025-theme-runtime research R10).
    Answer,
    /// The handler of a plugin's endpoint answers in the place of a theme's, and its answer is checked
    /// (specs/027-plugin-endpoints research R7). Handlers of what it emitted run then, and may only
    /// read their event and write to the log.
    Endpoint,
    /// The handler for the outcome of a call to a service runs, outside any request
    /// (specs/028-outbound-network research R2), and then those of what it emitted.
    Outcome,
    /// The answer is final. No extension code runs.
    Apply,
    /// The response is written; handlers of `response.sent` run, and everything of the request is
    /// discarded.
    Finalize,
    /// Handlers of system events and of changed content run, outside any request.
    System,
    /// The sitemap is about to be written, outside any request, and extensions are asked what is in it
    /// (specs/038-sitemaps-discovery research R4).
    Sitemap,
}

impl Phase {
    /// Every phase, in the order of a request, then the others.
    pub const ALL: &'static [Self] = &[
        Self::Start,
        Self::Observe,
        Self::Propose,
        Self::Answer,
        Self::Endpoint,
        Self::Outcome,
        Self::Apply,
        Self::Finalize,
        Self::System,
        Self::Sitemap,
    ];

    /// The name in documentation and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Observe => "observe",
            Self::Propose => "propose",
            Self::Answer => "answer",
            Self::Endpoint => "endpoint",
            Self::Outcome => "outcome",
            Self::Apply => "apply",
            Self::Finalize => "finalize",
            Self::System => "system",
            Self::Sitemap => "sitemap",
        }
    }

    /// Whether extension code that runs in this phase may make `call`. A call that is not allowed is
    /// refused, and has no other effect.
    ///
    /// ```
    /// use domain::extension::{HostCall, Phase};
    ///
    /// assert!(Phase::Propose.allows(HostCall::EventsRead));
    /// assert!(!Phase::Start.allows(HostCall::EventsRead));
    /// ```
    #[must_use]
    pub const fn allows(self, call: HostCall) -> bool {
        matches!(
            (self, call),
            (
                Self::Start
                    | Self::Propose
                    | Self::Answer
                    | Self::Endpoint
                    | Self::Outcome
                    | Self::Finalize
                    | Self::System
                    | Self::Sitemap,
                HostCall::LogWrite | HostCall::SettingsRead
            ) | (
                Self::Endpoint,
                HostCall::EndpointRequest
                    | HostCall::EndpointMessage
                    | HostCall::EndpointAnswer
                    | HostCall::EventsEmit
                    | HostCall::ServiceWait
            ) | (Self::Outcome, HostCall::EventsEmit)
                | (
                    Self::Endpoint | Self::Outcome,
                    HostCall::ServiceCall | HostCall::ServiceOutcome | HostCall::ServiceContent
                )
                | (
                    Self::Propose | Self::Finalize | Self::System,
                    HostCall::EventsRead | HostCall::EventsEmit | HostCall::ServiceCall
                )
                | (
                    Self::Propose,
                    HostCall::ResponsePropose | HostCall::ScriptPropose
                )
                | (
                    Self::Answer,
                    HostCall::ThemeRequest
                        | HostCall::ThemeFound
                        | HostCall::ThemeAsset
                        | HostCall::ThemeAnswer
                )
                | (
                    Self::Propose | Self::Answer | Self::Endpoint | Self::System | Self::Sitemap,
                    HostCall::ContentFind | HostCall::ContentRead
                )
                | (
                    Self::Sitemap,
                    HostCall::EventsRead | HostCall::SitemapAnswer
                )
        )
    }
}

/// A function of the host interface that extension code calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostCall {
    /// `whispercms:log.write`.
    LogWrite,
    /// `whispercms:settings.read`.
    SettingsRead,
    /// `whispercms:events.read`.
    EventsRead,
    /// `whispercms:theme.request`.
    ThemeRequest,
    /// `whispercms:theme.found`.
    ThemeFound,
    /// `whispercms:theme.asset`.
    ThemeAsset,
    /// `whispercms:theme.answer`.
    ThemeAnswer,
    /// `whispercms:content.find`.
    ContentFind,
    /// `whispercms:content.read`.
    ContentRead,
    /// `whispercms:response.propose`.
    ResponsePropose,
    /// `whispercms:script.propose`.
    ScriptPropose,
    /// `whispercms:plugin-events.emit`. What handles an event of a plugin may not make it, whatever
    /// its phase (specs/081-plugin-events research R5).
    EventsEmit,
    /// `whispercms:endpoint.request`.
    EndpointRequest,
    /// `whispercms:endpoint.message`.
    EndpointMessage,
    /// `whispercms:endpoint.answer`.
    EndpointAnswer,
    /// `whispercms:services.call`.
    ServiceCall,
    /// `whispercms:services.outcome`.
    ServiceOutcome,
    /// `whispercms:services.content`.
    ServiceContent,
    /// `whispercms:services-wait.wait`. Nothing but the handler of an endpoint may make it, so that no
    /// page ever waits for a service (Principle VI.1).
    ServiceWait,
    /// `whispercms:sitemap.answer`.
    SitemapAnswer,
}

impl HostCall {
    /// Every call there is.
    pub const ALL: &'static [Self] = &[
        Self::LogWrite,
        Self::SettingsRead,
        Self::EventsRead,
        Self::ThemeRequest,
        Self::ThemeFound,
        Self::ThemeAsset,
        Self::ThemeAnswer,
        Self::ContentFind,
        Self::ContentRead,
        Self::ResponsePropose,
        Self::ScriptPropose,
        Self::EventsEmit,
        Self::EndpointRequest,
        Self::EndpointMessage,
        Self::EndpointAnswer,
        Self::ServiceCall,
        Self::ServiceOutcome,
        Self::ServiceContent,
        Self::ServiceWait,
        Self::SitemapAnswer,
    ];

    /// The name in metrics and documentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LogWrite => "log.write",
            Self::SettingsRead => "settings.read",
            Self::EventsRead => "events.read",
            Self::ThemeRequest => "theme.request",
            Self::ThemeFound => "theme.found",
            Self::ThemeAsset => "theme.asset",
            Self::ThemeAnswer => "theme.answer",
            Self::ContentFind => "content.find",
            Self::ContentRead => "content.read",
            Self::ResponsePropose => "response.propose",
            Self::ScriptPropose => "script.propose",
            Self::EventsEmit => "plugin-events.emit",
            Self::EndpointRequest => "endpoint.request",
            Self::EndpointMessage => "endpoint.message",
            Self::EndpointAnswer => "endpoint.answer",
            Self::ServiceCall => "services.call",
            Self::ServiceOutcome => "services.outcome",
            Self::ServiceContent => "services.content",
            Self::ServiceWait => "services-wait.wait",
            Self::SitemapAnswer => "sitemap.answer",
        }
    }
}

/// What the handlers of one request may take together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestBudget {
    /// Units of work, as [`InvocationLimits::work`] counts them.
    pub work: u64,
    /// Processor time.
    pub time: Duration,
    /// How long they may take by the clock, with every other plugin that the request calls.
    pub clock: Duration,
}

impl RequestBudget {
    /// The budget of every request: about 20 ms of work on an ordinary machine, and at most 50 ms of
    /// processor time.
    pub const STANDARD: Self = Self {
        work: 40_000_000,
        time: Duration::from_millis(50),
        clock: Duration::from_secs(1),
    };

    /// The work and time of each of `handlers` handlers: an equal share, and never more than one
    /// invocation may take under `limits`. With no handlers, the limits of one invocation.
    ///
    /// ```
    /// use std::time::Duration;
    /// use domain::extension::{InvocationLimits, RequestBudget};
    ///
    /// let (work, time) = RequestBudget::STANDARD.share(4, &InvocationLimits::STANDARD);
    /// assert_eq!((work, time), (10_000_000, Duration::from_micros(12_500)));
    /// ```
    #[must_use]
    pub fn share(self, handlers: usize, limits: &InvocationLimits) -> (u64, Duration) {
        let count = u64::try_from(handlers.max(1)).unwrap_or(u64::MAX);
        let divisor = u32::try_from(handlers.max(1)).unwrap_or(u32::MAX);
        let work = (self.work / count).min(limits.work);
        let time = (self.time / divisor).min(limits.time);
        (work, time)
    }

    /// The least work and time that a call may get which an event of a plugin causes
    /// (specs/081-plugin-events research R6).
    pub const LEAST_PART: (u64, Duration) = (100_000, Duration::from_micros(100));

    /// The work and time of each of `calls` calls that the events of one handler cause: an equal part
    /// of what that handler `left` of its share, and never more than one invocation may take under
    /// `limits`. Nothing if there are no calls, or if a part would be less than [`Self::LEAST_PART`].
    ///
    /// ```
    /// use std::time::Duration;
    /// use domain::extension::{InvocationLimits, RequestBudget};
    ///
    /// let left = (10_000_000, Duration::from_millis(10));
    /// let parts = |calls| RequestBudget::parts(left, calls, &InvocationLimits::STANDARD);
    /// assert_eq!(parts(5), Some((2_000_000, Duration::from_millis(2))));
    /// assert_eq!(parts(1_000), None);
    /// ```
    #[must_use]
    pub fn parts(
        left: (u64, Duration),
        calls: usize,
        limits: &InvocationLimits,
    ) -> Option<(u64, Duration)> {
        let work = left
            .0
            .checked_div(u64::try_from(calls).unwrap_or(u64::MAX))?;
        let time = left.1 / u32::try_from(calls).unwrap_or(u32::MAX);
        let enough = work >= Self::LEAST_PART.0 && time >= Self::LEAST_PART.1;
        enough.then(|| (work.min(limits.work), time.min(limits.time)))
    }
}
