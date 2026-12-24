//! How much each plugin may have on its way (specs/028-outbound-network research R11).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use domain::service::CallRefusal;

/// The most calls of a plugin that wait to be made.
const WAITING: usize = 64;
/// The most calls that one handler hands over.
const HANDED: usize = 16;
/// The most calls of a plugin in a minute.
const IN_A_MINUTE: usize = 120;
const MINUTE: Duration = Duration::from_mins(1);
/// The most calls under way of a plugin, and of all together.
const UNDER_WAY: [usize; 2] = [4, 16];
/// The most handlers of a plugin that wait for a call at one time, and those of all together.
const WAITS: [usize; 2] = [2, 8];
/// The fewest bytes that a plugin may have waiting, the most, and those of all together.
const HELD: [usize; 3] = [1_280 << 10, 4 << 20, 32 << 20];

/// What each plugin may use, whatever the others do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shares {
    under_way: usize,
    held: usize,
}

impl Shares {
    /// The shares of so many `plugins`.
    pub(super) fn among(plugins: usize) -> Self {
        let plugins = plugins.max(1);
        let [each, all] = UNDER_WAY;
        let [fewest, most, together] = HELD;
        Self {
            under_way: (all / plugins).clamp(1, each),
            held: (together / plugins).clamp(fewest, most),
        }
    }
}

/// What one plugin uses.
#[derive(Debug, Default)]
pub(super) struct Room {
    /// The calls of handlers that still run.
    reserved: usize,
    /// The bytes of all calls that did not end.
    held: usize,
    /// The calls under way, until their plugin was told.
    under_way: usize,
    /// The handlers that wait for a call.
    waits: usize,
    /// When the calls of the last minute were handed over.
    recent: VecDeque<Instant>,
}

impl Room {
    /// Takes room at `now` for a call with so many `bytes`, while others are `waiting`, and its handler
    /// `handed` over so many before.
    pub(super) fn reserve(
        &mut self,
        shares: &Shares,
        waiting: usize,
        handed: usize,
        bytes: usize,
        now: Instant,
    ) -> Result<(), CallRefusal> {
        let full = waiting + self.reserved >= WAITING || self.held + bytes > shares.held;
        if handed >= HANDED || full {
            return Err(CallRefusal::Room);
        }
        self.may_call(now)?;
        self.reserved += 1;
        self.held += bytes;
        Ok(())
    }

    /// Takes room at `now` for a call with so many `bytes` that its handler waits for, while so many
    /// wait of `all` plugins.
    pub(super) fn wait(
        &mut self,
        shares: &Shares,
        all: usize,
        bytes: usize,
        now: Instant,
    ) -> Result<(), CallRefusal> {
        let [each, together] = WAITS;
        if self.waits >= each || all >= together || self.held + bytes > shares.held {
            return Err(CallRefusal::Room);
        }
        self.may_call(now)?;
        self.recent.push_back(now);
        self.waits += 1;
        self.held += bytes;
        Ok(())
    }

    /// Gives back all of a call with so many `bytes` that its handler waited for.
    pub(super) const fn waited(&mut self, bytes: usize) {
        self.waits -= 1;
        self.held -= bytes;
    }

    /// Whether another call may be made in this minute.
    fn may_call(&mut self, now: Instant) -> Result<(), CallRefusal> {
        let over = |then: &Instant| now.saturating_duration_since(*then) >= MINUTE;
        while self.recent.front().is_some_and(over) {
            self.recent.pop_front();
        }
        let few = self.recent.len() + self.reserved < IN_A_MINUTE;
        few.then_some(()).ok_or(CallRefusal::Minute)
    }

    /// Gives back what was reserved for a call with so many `bytes`.
    pub(super) const fn release(&mut self, bytes: usize) {
        self.reserved -= 1;
        self.held -= bytes;
    }

    /// Lets a call wait for which there was room at `now`.
    pub(super) fn commit(&mut self, now: Instant) {
        self.reserved -= 1;
        self.recent.push_back(now);
    }

    /// Whether one more call may be under way.
    pub(super) const fn has_place(&self, shares: &Shares) -> bool {
        self.under_way < shares.under_way
    }

    /// Takes the place of a call under way.
    pub(super) const fn begin(&mut self) {
        self.under_way += 1;
    }

    /// Gives it back, as the call waits again.
    pub(super) const fn pause(&mut self) {
        self.under_way -= 1;
    }

    /// Gives back all of a call under way with so many `bytes`.
    pub(super) const fn gone(&mut self, bytes: usize) {
        self.under_way -= 1;
        self.held -= bytes;
    }

    /// The bytes that are held.
    pub(super) const fn held(&self) -> usize {
        self.held
    }
}
