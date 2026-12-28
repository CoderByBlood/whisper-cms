//! When a running server makes a new instance of a commit, after others failed
//! (specs/040-blue-green-swaps research R9).

use std::time::{Duration, Instant};

use domain::repository::CommitId;

use super::follow::Tries;
use crate::configuration::Invalid;
use crate::serving::StartError;

/// Where the making of an instance is, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// The repository is read, and the branch that is to be served is verified.
    Repository,
    /// The repository is checked.
    Integrity,
    /// The configuration and the policy are read.
    Configuration,
    /// The extensions are checked and loaded.
    Extensions,
    /// The content is read into an index of its own.
    Content,
    /// The certificate in use is held against the host names of the site.
    Certificate,
    /// The plugins are told that they started.
    Started,
    /// The sitemap is written.
    Sitemap,
    /// The sample pages are made.
    Pages,
    /// Visitors get the instance.
    Exchange,
}

impl Step {
    /// All of them.
    pub const ALL: [Self; 10] = [
        Self::Repository,
        Self::Integrity,
        Self::Configuration,
        Self::Extensions,
        Self::Content,
        Self::Certificate,
        Self::Started,
        Self::Sitemap,
        Self::Pages,
        Self::Exchange,
    ];

    /// A short, stable name for the log and the metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Integrity => "integrity",
            Self::Configuration => "configuration",
            Self::Extensions => "extensions",
            Self::Content => "content",
            Self::Certificate => "certificate",
            Self::Started => "started",
            Self::Sitemap => "sitemap",
            Self::Pages => "pages",
            Self::Exchange => "exchange",
        }
    }
}

/// Why no instance could be made of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// At which step.
    pub step: Step,
    /// Why, for the log: no secret and no text of the site.
    pub reason: String,
    /// The problems of files, if they are the reason.
    pub problems: Option<Invalid>,
    /// Whether it can work without another commit, later.
    pub passing: bool,
}

impl Failure {
    /// The failure at `step` for this `reason`, which passes or lies in the commit.
    #[must_use]
    pub const fn new(step: Step, reason: String, passing: bool) -> Self {
        Self {
            step,
            reason,
            problems: None,
            passing,
        }
    }

    /// That of the steps of a start.
    #[must_use]
    pub fn of(step: Step, error: StartError) -> Self {
        let (reason, passing) = (error.to_string(), error.is_passing());
        Self {
            problems: error.into_problems(),
            ..Self::new(step, reason, passing)
        }
    }
}

/// When the next instance may be made. Another commit than the one that failed may be tried at once. The same one is
/// tried again only if the failure can pass, six times at most, with pauses as after a failed fetch.
///
/// ```
/// # use std::time::{Duration, Instant};
/// # use application::live::{Failure, Step, Swaps};
/// # use domain::repository::CommitId;
/// let (one, now) = (CommitId::from_bytes([1; 20]), Instant::now());
/// let mut swaps = Swaps::new(Duration::from_mins(1));
/// assert!(swaps.is_due(&one, now));
/// let mistake = Failure::new(Step::Pages, "the front page is empty".to_owned(), false);
/// swaps.failed(one.clone(), mistake, now);
/// assert!(!swaps.is_due(&one, now));
/// assert!(swaps.is_due(&CommitId::from_bytes([2; 20]), now));
/// ```
#[derive(Clone, Debug)]
pub struct Swaps {
    minute: Duration,
    last: Option<Failed>,
}

/// The last failure.
#[derive(Clone, Debug)]
struct Failed {
    commit: CommitId,
    failure: Failure,
    tries: Tries,
    next: Option<Instant>,
}

impl Swaps {
    /// None failed so far. The pauses are of so many times this `minute`.
    #[must_use]
    pub const fn new(minute: Duration) -> Self {
        Self { minute, last: None }
    }

    /// When the commit that failed is due again; `None` if none is.
    #[must_use]
    pub fn next(&self) -> Option<Instant> {
        self.last.as_ref().and_then(|last| last.next)
    }

    /// Whether an instance may be made of `commit` at `now`.
    #[must_use]
    pub fn is_due(&self, commit: &CommitId, now: Instant) -> bool {
        self.held(commit, now).is_none()
    }

    /// Why none may be made of `commit` at `now`: the last failure, if it was that of this commit, which is not due again.
    #[must_use]
    pub fn held(&self, commit: &CommitId, now: Instant) -> Option<&Failure> {
        let waits = |last: &&Failed| last.next.is_none_or(|next| next > now);
        self.of(commit).filter(waits).map(|last| &last.failure)
    }

    /// None could be made of `commit` because of `failure`, which was found at `now`.
    pub fn failed(&mut self, commit: CommitId, failure: Failure, now: Instant) {
        let before = self.of(&commit).map(|last| last.tries);
        let mut tries = before.unwrap_or_else(|| Tries::new(self.minute));
        let pause = if failure.passing {
            tries.failed()
        } else {
            None
        };
        self.last = Some(Failed {
            next: pause.map(|pause| now + pause),
            commit,
            failure,
            tries,
        });
    }

    /// One was made, and is present.
    pub fn succeeded(&mut self) {
        self.last = None;
    }

    fn of(&self, commit: &CommitId) -> Option<&Failed> {
        self.last.as_ref().filter(|last| last.commit == *commit)
    }
}
