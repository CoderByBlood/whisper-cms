//! A running server keeps in step with its repository (specs/039-live-content-updates).

mod changes;
mod follow;
mod look;
mod report;
mod swaps;
mod told;
mod turns;

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Instant;

pub use changes::{Published, changes};
pub use follow::{Event, Following};
pub use look::{Looks, News, Waiting, Watched, Why};
pub use report::{Report, Reports};
pub use swaps::{Failure, Step, Swaps};
pub use told::{Before, Told, ToldStore};
pub use turns::{Turn, Turns};

use crate::serving::{Answers, Current};
use crate::shared::Shared;

/// The site that is present, for a port that asks for something that can be printed: the site itself would say too much.
pub struct Present<S> {
    site: Arc<S>,
    ended: bool,
}

impl<S> Present<S> {
    /// Whether it is `site`, for as long as nothing ended.
    fn is(&self, site: &Arc<S>) -> bool {
        !self.ended && Arc::ptr_eq(&self.site, site)
    }
}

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
            present: Arc::new(L::from(Present { site, ended: false })),
            site: PhantomData,
        }
    }

    /// The present site.
    #[must_use]
    pub fn present(&self) -> Arc<S> {
        self.present.change(|present| Arc::clone(&present.site))
    }

    /// Answers from `site` from now on, and gives the one before. If it [ended](Self::end), it stays as it is, and there
    /// is none before.
    pub fn exchange(&self, site: Arc<S>) -> Option<Arc<S>> {
        self.present
            .tell(|present| (!present.ended).then(|| std::mem::replace(&mut present.site, site)))
    }

    /// Whether `site` is the present one, and nothing [ended](Self::end).
    pub fn is_present(&self, site: &Arc<S>) -> bool {
        self.present.change(|present| present.is(site))
    }

    /// Waits until `site` is not the present one any more, but not longer than until `until`. Blocks.
    pub fn wait(&self, site: &Arc<S>, until: Instant) {
        self.present
            .wait(Some(until), |present| (!present.is(site)).then_some(()));
    }

    /// No other site follows the present one here, and it is given to no new visitor. Whoever waits is woken. Requests
    /// that have it still get their answers (specs/040-blue-green-swaps research R7).
    pub fn end(&self) {
        self.present.tell(|present| present.ended = true);
    }

    /// Whether it ended.
    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.present.change(|present| present.ended)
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
