//! What an operator is told of, and how often (specs/039-live-content-updates FR-030).

use domain::repository::{BranchUpdate, CommitId};
use jiff::{SignedDuration, Timestamp};

use super::look::Why;

/// After this time, something that is still so is told again.
const AGAIN: SignedDuration = SignedDuration::from_hours(24);

/// Something that keeps a server from being in step with its repository.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// This commit is not served.
    Waiting(CommitId, Why),
    /// The branch of an environment, the served one or another, did not get to its newest commit.
    Held(Box<BranchUpdate>),
    /// The working copy was left as it is, for this reason.
    WorkingCopy(String),
    /// Something failed that the next look tries again.
    Failed(String),
}

impl Report {
    /// The `outcome` of this in the metric `whisper.live.updates`. The working copy has none, as the site is served without
    /// it.
    #[must_use]
    pub const fn outcome(&self) -> Option<&'static str> {
        match self {
            Self::Waiting(_, why) => Some(why.kind()),
            Self::Held(_) => Some("refused"),
            Self::WorkingCopy(_) => None,
            Self::Failed(_) => Some("failed"),
        }
    }

    /// Whether `other` says the same. Further commits after a refused one do not make another problem of it.
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Held(one), Self::Held(other)) if one.refusal.is_some() => {
                one.environment == other.environment && one.refusal == other.refusal
            }
            _ => self == other,
        }
    }
}

/// What was told in the last day.
#[derive(Debug, Default)]
pub struct Reports {
    told: Vec<(Report, Timestamp)>,
}

impl Reports {
    /// Those of the `found` that are to be told `now`: each once, and again after a day.
    pub fn due(&mut self, found: impl IntoIterator<Item = Report>, now: Timestamp) -> Vec<Report> {
        self.told
            .retain(|(_, when)| now.duration_since(*when) < AGAIN);
        let first = self.told.len();
        for report in found {
            if self.told.iter().all(|(told, _)| !told.is(&report)) {
                self.told.push((report, now));
            }
        }
        let due = self.told.iter().skip(first);
        due.map(|(report, _)| report.clone()).collect()
    }
}
