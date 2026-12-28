//! What the log was told a short while ago, so that strangers cannot fill it.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the same thing is not said again.
const QUIET: Duration = Duration::from_mins(1);

/// When each thing was last said. There must be only so many things, whatever strangers send.
#[derive(Debug)]
pub(crate) struct Said<K>(
    /// Interior mutability: requests on every thread are refused.
    Mutex<HashMap<K, Instant>>,
);

impl<K> Default for Said<K> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Eq + Hash> Said<K> {
    /// Whether to say `what` now.
    pub(crate) fn says(&self, what: K) -> bool {
        let mut said = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        let quiet = said
            .get(&what)
            .is_some_and(|then| now.duration_since(*then) < QUIET);
        if !quiet {
            said.insert(what, now);
        }
        !quiet
    }
}
