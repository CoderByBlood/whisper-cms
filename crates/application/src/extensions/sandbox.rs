//! The ports that run extensions, and that remember how they did
//! (specs/021-extension-sandbox-host/contracts/library-api.md).

use std::collections::BTreeMap;
use std::time::Duration;

use domain::extension::{
    Access, Capability, Ending, EntryPoint, Event, Health, HostCall, InvocationLimits, Phase, Voice,
};
use domain::policy::ExtensionId;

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

/// What came of running an extension once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// How it ended.
    pub ending: Ending,
    /// The units of work that it did, those of the host for it included.
    pub work: u64,
    /// The lines that it wrote, also those before it failed.
    pub lines: Vec<LogLine>,
    /// How many more it wanted to write than it may.
    pub lines_left_out: u64,
    /// How often it was denied each capability.
    pub denied: BTreeMap<Capability, u64>,
    /// How often it made each call that its phase does not allow (specs/022-event-bus-phases R6).
    pub out_of_phase: BTreeMap<HostCall, u64>,
}

impl Invocation {
    /// One that ended as `ending` and did nothing.
    #[must_use]
    pub const fn ended(ending: Ending) -> Self {
        Self {
            ending,
            work: 0,
            lines: Vec::new(),
            lines_left_out: 0,
            denied: BTreeMap::new(),
            out_of_phase: BTreeMap::new(),
        }
    }
}

/// What to run of a module, and how much it may take (specs/022-event-bus-phases research R8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The function that is called.
    pub entry: EntryPoint,
    /// The event that it handles, which `whispercms:events` `read` gives.
    pub event: Option<Event>,
    /// The most units of work that it may do, if the limits of an invocation allow as many.
    pub work: u64,
    /// The most time that it may take, the wait for a free place included, if the limits of an
    /// invocation allow as much.
    pub time: Duration,
}

impl Call {
    /// The start of an extension, with `limits`.
    #[must_use]
    pub const fn start(limits: &InvocationLimits) -> Self {
        Self {
            entry: EntryPoint::Start,
            event: None,
            work: limits.work,
            time: limits.time,
        }
    }

    /// The handling of `event`, with at most `work` and `time`.
    #[must_use]
    pub const fn event(event: Event, work: u64, time: Duration) -> Self {
        Self {
            entry: EntryPoint::Event,
            event: Some(event),
            work,
            time,
        }
    }

    /// The phase in which it runs, which says what it may call.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.event
            .as_ref()
            .map_or(Phase::Start, |event| event.name().phase())
    }

    /// The number of the event and the length of its data, which the entry point gets.
    #[must_use]
    pub fn arguments(&self) -> (i32, i32) {
        self.event.as_ref().map_or((0, 0), |event| {
            let length = i32::try_from(event.data().len()).unwrap_or(i32::MAX);
            (event.name().number(), length)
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
    /// host that the phase of `call` does not allow returns `-1` and is counted.
    ///
    /// Never panics and never waits for anything but a free place, within the limit of time. The
    /// same module, call, and access give the same result on every platform, unless the time ran
    /// out or there was no place. Writes nothing to the log: the caller gets the lines.
    fn run(&self, module: &Self::Module, call: &Call, access: &Access) -> Invocation;
}

/// What a server remembers about one extension while it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionState {
    /// Whether it may be invoked.
    pub health: Health,
    /// How much of it got into the log.
    pub voice: Voice,
}

/// Remembers the state of each extension while the server runs, and no longer.
pub trait ExtensionStates: Send + Sync {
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
