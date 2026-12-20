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
        let recently = |then| now.saturating_sub(then) < Self::MINUTE;
        if self.said_slow.is_some_and(recently) {
            return (self, false);
        }
        let next = Self {
            said_slow: Some(now),
            ..self
        };
        (next, true)
    }
}
