//! How much of an extension gets into the log (specs/021-extension-sandbox-host FR-026, FR-027).
//!
//! Every moment is the time since some beginning that the caller keeps to, such as the server's start.

use std::time::Duration;

use crate::service::CallRefusal;

/// What was written to the log about an extension in the present minute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    began: Option<Duration>,
    written: usize,
    said_left_out: bool,
    /// When each warning was last said, in the order of [`Warning::ALL`].
    said: [Option<Duration>; Warning::ALL.len()],
}

/// A warning about an extension, which the log has once in a minute at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Warning {
    /// It is slow.
    Slow,
    /// The computer was busy, so that it took long by the clock, or was not done in time.
    Delayed,
    /// It made a call that its phase does not allow (specs/022-event-bus-phases research R11).
    OutOfPhase,
    /// Proposals of it were refused (specs/026-plugin-response-proposals FR-003).
    Refused,
    /// Events that it emitted were refused (specs/081-plugin-events FR-010).
    NotEmitted,
    /// It left too little of its share for what its events would cause (specs/081-plugin-events FR-019).
    TooLittle,
    /// It used up its part while it handled an event of another plugin (specs/081-plugin-events FR-019).
    UsedUp,
    /// Calls of it to services were refused for this reason (specs/028-outbound-network).
    NotCalled(CallRefusal),
}

impl Warning {
    /// Every one.
    pub const ALL: [Self; 15] = [
        Self::Slow,
        Self::Delayed,
        Self::OutOfPhase,
        Self::Refused,
        Self::NotEmitted,
        Self::TooLittle,
        Self::UsedUp,
        Self::NotCalled(CallRefusal::Phase),
        Self::NotCalled(CallRefusal::Capability),
        Self::NotCalled(CallRefusal::Malformed),
        Self::NotCalled(CallRefusal::Service),
        Self::NotCalled(CallRefusal::Room),
        Self::NotCalled(CallRefusal::Minute),
        Self::NotCalled(CallRefusal::Chain),
        Self::NotCalled(CallRefusal::Time),
    ];
}

/// How much of what an invocation wants to write goes to the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    /// How many of its lines, the first ones.
    pub lines: usize,
    /// Whether the log has to say now that lines are left out. Once in a minute is enough.
    pub say_left_out: bool,
}

impl Voice {
    /// The lines in a minute.
    pub const LINES: usize = 100;
    /// The length of a minute.
    pub const MINUTE: Duration = Duration::from_mins(1);

    /// How many of `wanted` lines go to the log at `now`. `left_out` says whether more were wanted
    /// that are already given up. A minute begins with the first line after the last one is over.
    #[must_use = "the returned voice has to replace this one"]
    pub fn allow(self, now: Duration, wanted: usize, left_out: bool) -> (Self, Allowance) {
        let over = |began| now.saturating_sub(began) >= Self::MINUTE;
        let present = if self.began.is_none_or(over) {
            Self {
                began: Some(now),
                said: self.said,
                ..Self::default()
            }
        } else {
            self
        };
        let lines = wanted.min(Self::LINES.saturating_sub(present.written));
        let missing = left_out || lines < wanted;
        let next = Self {
            written: present.written + lines,
            said_left_out: present.said_left_out || missing,
            ..present
        };
        let say_left_out = missing && !present.said_left_out;
        (
            next,
            Allowance {
                lines,
                say_left_out,
            },
        )
    }

    /// Whether the log is to say `warning` at `now`, which it does once in a minute, whatever else it
    /// says.
    #[must_use = "the returned voice has to replace this one"]
    pub fn warn(self, warning: Warning, now: Duration) -> (Self, bool) {
        let mut said = self.said;
        let mut say = false;
        let over = |then| now.saturating_sub(then) >= Self::MINUTE;
        for (one, last) in Warning::ALL.into_iter().zip(&mut said) {
            if one == warning && last.is_none_or(over) {
                *last = Some(now);
                say = true;
            }
        }
        (Self { said, ..self }, say)
    }
}
