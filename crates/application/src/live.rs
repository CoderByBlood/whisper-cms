//! A running server keeps in step with its repository (specs/039-live-content-updates).

mod changes;
mod follow;
mod look;
mod report;
mod told;
mod turns;

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Instant;

pub use changes::{Published, changes};
pub use follow::{Event, Following};
pub(crate) use look::changed_configuration;
pub use look::{Looks, Waiting, Watched, Why};
pub use report::{Report, Reports};
pub use told::{Before, Told, ToldError, ToldStore};
pub use turns::{Turn, Turns};

use crate::serving::{Answers, Current};
use crate::shared::Shared;

/// The site that is present, for a port that asks for something that can be printed: the site itself would say too much.
pub struct Present<S>(Arc<S>);

impl<S> fmt::Debug for Present<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Present").finish_non_exhaustive()
    }
}

/// The site that a server answers from, which is exchanged as a whole when a commit is taken up. A request takes it
/// once, so that it sees one commit only; the one before goes with the last request that uses it (research R7). All
/// clones have the same.
pub struct Live<S, L> {
    present: Arc<L>,
    site: PhantomData<fn() -> S>,
}

impl<S, L: Shared<Present<S>>> Live<S, L> {
    /// Answers from `site` at first.
    pub fn new(site: Arc<S>) -> Self {
        Self {
            present: Arc::new(L::from(Present(site))),
            site: PhantomData,
        }
    }

    /// The present site.
    #[must_use]
    pub fn present(&self) -> Arc<S> {
        self.present.change(|present| Arc::clone(&present.0))
    }

    /// Answers from `site` from now on, and gives the one before.
    pub fn exchange(&self, site: Arc<S>) -> Arc<S> {
        self.present
            .tell(|present| std::mem::replace(&mut present.0, site))
    }

    /// Whether `site` is the present one.
    pub fn is_present(&self, site: &Arc<S>) -> bool {
        self.present.change(|present| Arc::ptr_eq(&present.0, site))
    }

    /// Waits until `site` is not the present one any more, but not longer than until `until`. Blocks.
    pub fn wait(&self, site: &Arc<S>, until: Instant) {
        self.present.wait(Some(until), |present| {
            (!Arc::ptr_eq(&present.0, site)).then_some(())
        });
    }
}

impl<S: Answers, L: Shared<Present<S>>> Current for Live<S, L> {
    type Answers = S;

    fn now(&self) -> Arc<S> {
        self.present()
    }
}

// Derived, it would ask that the site can be cloned too.
impl<S, L> Clone for Live<S, L> {
    fn clone(&self) -> Self {
        Self {
            present: Arc::clone(&self.present),
            site: PhantomData,
        }
    }
}

// The site itself says too much.
impl<S, L> fmt::Debug for Live<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Live").finish_non_exhaustive()
    }
}
