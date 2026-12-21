//! A host for native unit tests of handlers.

use std::cell::RefCell;

use crate::{Event, Host, Level};

/// A [`Host`] for native unit tests: it records the lines that a handler writes, and gives the
/// event that it was set up with.
///
/// It decides nothing as a server does: it neither checks phases, nor cuts lines, nor counts
/// work. To run a plugin as a server would, use `whisper extension test` or the crate
/// `whispercms-test`.
///
/// ```
/// use whispercms::{Host, Level, LogError, Recorder, SystemStarted};
///
/// let host = Recorder::new().over_limit_after(1);
/// assert_eq!(host.info("one"), Ok(()));
/// assert_eq!(host.info("two"), Err(LogError::OverLimit));
/// assert_eq!(host.lines(), [(Level::Info, "one".to_owned())]);
///
/// let started = SystemStarted { commit: "abc".to_owned(), ..SystemStarted::default() };
/// let host = Recorder::new().with_event(&started);
/// assert_eq!(host.event::<SystemStarted>(), Ok(started));
/// ```
#[derive(Debug, Default)]
pub struct Recorder {
    denying: bool,
    limit: Option<usize>,
    event: Option<Vec<u8>>,
    // Interior mutability: a handler writes through `&self`, as it does to the real host.
    lines: RefCell<Vec<(Level, String)>>,
}

impl Recorder {
    /// A host that grants `log`, takes every line, and has no event to read.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same host, as on a site that does not grant `log`.
    #[must_use]
    pub fn denying_log(mut self) -> Self {
        self.denying = true;
        self
    }

    /// The same host, which takes `lines` lines and leaves out the rest.
    #[must_use]
    pub fn over_limit_after(mut self, lines: usize) -> Self {
        self.limit = Some(lines);
        self
    }

    /// The same host, which gives `event` when it is read.
    #[must_use]
    pub fn with_event(mut self, event: &impl Event) -> Self {
        self.event = Some(event.to_json());
        self
    }

    /// The lines that were written, in order.
    #[must_use]
    pub fn lines(&self) -> Vec<(Level, String)> {
        self.lines.borrow().clone()
    }
}

impl Host for Recorder {
    fn write(&self, level: Level, text: &str) -> i32 {
        let mut lines = self.lines.borrow_mut();
        if self.denying {
            1
        } else if self.limit.is_some_and(|limit| lines.len() >= limit) {
            2
        } else {
            lines.push((level, text.to_owned()));
            0
        }
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        let Some(data) = &self.event else {
            return -1;
        };
        if let Some(room) = into.get_mut(..data.len()) {
            room.copy_from_slice(data);
        }
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }
}
