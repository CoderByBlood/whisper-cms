//! What the plugins that one request calls have taken of its time
//! (specs/022-event-bus-phases FR-014 to FR-014b).

use std::time::Duration;

use domain::extension::RequestBudget;

use crate::extensions::Spent;

/// The time that a request's plugins took so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::extensions) struct RequestTime {
    /// By the clock, all of them.
    taken: Duration,
    /// The handlers of its events, without its endpoint, which has limits of its own.
    pub(in crate::extensions) handlers: Spent,
    /// Whether it was said that these took long.
    told: bool,
}

impl RequestTime {
    /// How long the next one may take by the clock.
    pub(in crate::extensions) const fn left(&self) -> Duration {
        RequestBudget::STANDARD.clock.saturating_sub(self.taken)
    }

    /// Adds what one `spent`, which is a `handler` of an event or the endpoint.
    pub(in crate::extensions) fn add(&mut self, spent: Spent, handler: bool) {
        self.taken += spent.clock;
        if handler {
            self.handlers.clock += spent.clock;
            self.handlers.processor += spent.processor;
        }
    }

    /// Whether the handlers took longer by the clock than the processor time that they have together. It is
    /// so once for each request.
    pub(in crate::extensions) fn turns_late(&mut self) -> bool {
        let late = !self.told && self.handlers.clock > RequestBudget::STANDARD.time;
        self.told |= late;
        late
    }
}
