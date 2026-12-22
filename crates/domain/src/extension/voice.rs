//! How much of an extension gets into the log (specs/021-extension-sandbox-host FR-026, FR-027).
//!
//! Every moment is the time since some beginning that the caller keeps to, such as the server's start.

use std::time::Duration;

/// What was written to the log about an extension in the present minute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    began: Option<Duration>,
    written: usize,
    said_left_out: bool,
    said_slow: Option<Duration>,
    said_out_of_phase: Option<Duration>,
    said_refused: Option<Duration>,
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
                said_slow: self.said_slow,
                said_out_of_phase: self.said_out_of_phase,
                said_refused: self.said_refused,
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

    /// Whether the log is to say at `now` that the extension is slow, which it does once in a minute.
    #[must_use = "the returned voice has to replace this one"]
    pub fn slow(self, now: Duration) -> (Self, bool) {
        let (said_slow, say) = Self::once_a_minute(self.said_slow, now);
        (Self { said_slow, ..self }, say)
    }

    /// Whether the log is to say at `now` that the extension made a call that its phase does not
    /// allow, which it does once in a minute (specs/022-event-bus-phases research R11).
    #[must_use = "the returned voice has to replace this one"]
    pub fn out_of_phase(self, now: Duration) -> (Self, bool) {
        let (said_out_of_phase, say) = Self::once_a_minute(self.said_out_of_phase, now);
        let next = Self {
            said_out_of_phase,
            ..self
        };
        (next, say)
    }

    /// Whether the log is to say at `now` that proposals of the extension were refused, which it does
    /// once in a minute (specs/026-plugin-response-proposals FR-003).
    #[must_use = "the returned voice has to replace this one"]
    pub fn refused(self, now: Duration) -> (Self, bool) {
        let (said_refused, say) = Self::once_a_minute(self.said_refused, now);
        let next = Self {
            said_refused,
            ..self
        };
        (next, say)
    }

    /// When something last said at `said` was last said after `now`, and whether it is said now.
    fn once_a_minute(said: Option<Duration>, now: Duration) -> (Option<Duration>, bool) {
        let recently = |then| now.saturating_sub(then) < Self::MINUTE;
        if said.is_some_and(recently) {
            (said, false)
        } else {
            (Some(now), true)
        }
    }
}
