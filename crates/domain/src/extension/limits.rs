//! What one invocation of an extension may take, and how it ends
//! (specs/021-extension-sandbox-host research R3 to R5, R9).

use std::time::Duration;

/// The most that one invocation may take. The same for every extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvocationLimits {
    /// Its work in units: an instruction is one, and what the host does for it is counted too.
    pub work: u64,
    /// The time that a processor may work on it. That in which it is paused is not its own.
    pub time: Duration,
    /// How long it may take by the clock, the wait for a free place included and that for services aside.
    pub clock: Duration,
    /// The work between two looks at the clock. A call that may do only a part of the work gets as large a
    /// part of this, so that its time is looked at as often.
    pub portion: u64,
    /// The bytes of its memory.
    pub memory: usize,
    /// The entries of its tables together.
    pub table_entries: usize,
    /// How many tables it may have.
    pub tables: usize,
    /// How deep its calls may be nested.
    pub depth: usize,
    /// The bytes of values and locals on its stack.
    pub stack: usize,
    /// How many invocations run at the same moment at most, of all extensions together. On a computer with
    /// fewer processors, only as many as it has.
    pub at_once: usize,
    /// The bytes of one line for the log.
    pub line: usize,
    /// The lines for the log.
    pub lines: usize,
}

impl InvocationLimits {
    /// The limits that servers have.
    pub const STANDARD: Self = Self {
        work: 20_000_000,
        time: Duration::from_millis(100),
        clock: Duration::from_secs(1),
        portion: 200_000,
        memory: 16 << 20,
        table_entries: 50_000,
        tables: 10,
        depth: 1_000,
        stack: 1 << 20,
        at_once: 16,
        line: 1_000,
        lines: 20,
    };
}

/// How an invocation ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ending {
    /// It came to its end.
    Completed,
    /// The code did something that WebAssembly or the host interface does not allow.
    Fault {
        /// What.
        reason: String,
    },
    /// It reached the limit of its work.
    OutOfWork,
    /// It reached the limit of its processor time.
    OutOfTime,
    /// It was not done after the time that it may take by the clock, although it had not used up its own:
    /// the computer was busy with something else.
    Overdue,
    /// It came to its end, and what a theme's handler answered cannot be used
    /// (specs/025-theme-runtime research R9).
    BadAnswer {
        /// Why, without anything of the answer.
        reason: String,
    },
    /// There was no free place for it in time. Nothing of it ran.
    Busy,
    /// It handled an event of another plugin, and used up the part of the work or time that this
    /// plugin left it (specs/081-plugin-events FR-019). What it did has no effect.
    UsedUp,
}

impl Ending {
    /// Whether the extension is to blame, so that it counts towards quarantine.
    #[must_use]
    pub const fn is_failure(&self) -> bool {
        match self {
            Self::Completed | Self::Busy | Self::UsedUp | Self::Overdue => false,
            Self::Fault { .. } | Self::OutOfWork | Self::OutOfTime | Self::BadAnswer { .. } => true,
        }
    }

    /// The name in metrics and reports.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Fault { .. } => "fault",
            Self::OutOfWork => "out-of-work",
            Self::OutOfTime => "out-of-time",
            Self::Overdue => "overdue",
            Self::BadAnswer { .. } => "bad-answer",
            Self::Busy => "busy",
            Self::UsedUp => "used-up",
        }
    }
}

impl std::fmt::Display for Ending {
    /// The end of the sentence "it …".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Completed => f.write_str("came to its end"),
            Self::Fault { reason } => write!(f, "failed: {reason}"),
            Self::OutOfWork => f.write_str("did more work than an extension may at a time"),
            Self::OutOfTime => f.write_str("took longer than an extension may at a time"),
            Self::Overdue => {
                f.write_str("was not done in time, as the computer was busy with other things")
            }
            Self::BadAnswer { reason } => write!(f, "gave an answer that cannot be used: {reason}"),
            Self::Busy => f.write_str("found no free place, as too many extensions were running"),
            Self::UsedUp => f.write_str("used up what the sender of an event left for it"),
        }
    }
}
