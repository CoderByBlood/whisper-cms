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
    /// Handlers of `request.received`, `content.resolved`, and `response.answering` run.
    Propose,
    /// The theme decides what of the proposals is used. No extension code runs in this version.
    Apply,
    /// The response is written; handlers of `response.sent` run, and everything of the request is
    /// discarded.
    Finalize,
    /// Handlers of system events run, outside any request.
    System,
}

impl Phase {
    /// Every phase, in the order of a request, then the others.
    pub const ALL: &'static [Self] = &[
        Self::Start,
        Self::Observe,
        Self::Propose,
        Self::Apply,
        Self::Finalize,
        Self::System,
    ];

    /// The name in documentation and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Observe => "observe",
            Self::Propose => "propose",
            Self::Apply => "apply",
            Self::Finalize => "finalize",
            Self::System => "system",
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
                Self::Start | Self::Propose | Self::Finalize | Self::System,
                HostCall::LogWrite
            ) | (
                Self::Propose | Self::Finalize | Self::System,
                HostCall::EventsRead
            )
        )
    }
}

/// A function of the host interface that extension code calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostCall {
    /// `whispercms:log.write`.
    LogWrite,
    /// `whispercms:events.read`.
    EventsRead,
}

impl HostCall {
    /// Every call there is.
    pub const ALL: &'static [Self] = &[Self::LogWrite, Self::EventsRead];

    /// The name in metrics and documentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LogWrite => "log.write",
            Self::EventsRead => "events.read",
        }
    }
}

/// What the handlers of one request may take together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestBudget {
    /// Units of work, as [`InvocationLimits::work`] counts them.
    pub work: u64,
    /// Time.
    pub time: Duration,
}

impl RequestBudget {
    /// The budget of every request: about 20 ms of work on an ordinary machine, and at most 50 ms.
    pub const STANDARD: Self = Self {
        work: 40_000_000,
        time: Duration::from_millis(50),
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
}
