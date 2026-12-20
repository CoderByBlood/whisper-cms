//! The ports that run extensions, and that remember how they did
//! (specs/021-extension-sandbox-host/contracts/library-api.md).

use std::collections::BTreeMap;

use domain::extension::{Access, Capability, Ending, EntryPoint, Health, Voice};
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
        }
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

    /// Runs `entry` of `module` once, in a new instance that is gone afterwards, with the
    /// capabilities of `access`. A module without that entry point is only made an instance of.
    ///
    /// Never panics and never waits for anything but a free place, within the limit of time. The
    /// same module, entry point, and access give the same result on every platform, unless the time
    /// ran out or there was no place. Writes nothing to the log: the caller gets the lines.
    fn run(&self, module: &Self::Module, entry: EntryPoint, access: &Access) -> Invocation;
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
