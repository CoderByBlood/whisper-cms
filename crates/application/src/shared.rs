//! What several threads change while a server runs. Only adapters keep such a thing; the application says how
//! it changes (constitution XV).

use std::fmt;
use std::time::Instant;

/// A value that several threads change, one after the other.
pub trait Shared<V>: From<V> + Send + Sync + fmt::Debug + 'static {
    /// Applies `change` to the value, and gives what it gives. No other change comes between.
    ///
    /// `change` must not come back to this value.
    fn change<R>(&self, change: impl FnOnce(&mut V) -> R) -> R;

    /// The same, and wakes everyone who [waits](Self::wait).
    fn tell<R>(&self, change: impl FnOnce(&mut V) -> R) -> R;

    /// Waits until `look` gives something for the value: it looks at once, and again after each
    /// [`Self::tell`]. `None` if it gives nothing until `until`. Blocks.
    ///
    /// `look` must not come back to this value.
    fn wait<R>(&self, until: Option<Instant>, look: impl FnMut(&mut V) -> Option<R>) -> Option<R>;
}
