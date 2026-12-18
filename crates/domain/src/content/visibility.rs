//! What visitors see, and from when (specs/011-publishing-states research R1).
//!
//! An item's visibility depends on its status, its date, and the pages above it, which are fixed
//! for a commit, and on the moment it is asked about, which is not. [`VisibleFrom`] holds the
//! fixed part, so whether visitors see an item at a moment is one comparison.

use jiff::Timestamp;

use super::{ContentDate, ContentStatus, Details};

/// From when visitors see an item. Ordered `Always`, then `From` by instant, then `Never`, so the
/// later of two values is their maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisibleFrom {
    /// At every moment: a published page without a date.
    Always,
    /// From this instant on, that instant included: a published or scheduled item's date.
    From(Timestamp),
    /// At no moment: a draft or private item, or one below a hidden page.
    Never,
}

impl VisibleFrom {
    /// An item's own value, from the status and date in its `details`, without the pages above
    /// it: `Never` for a draft or private item, `From` its date for a published or scheduled one,
    /// and `Always` for a published page without a date.
    #[must_use]
    pub fn of(details: &Details) -> Self {
        match (
            details.status,
            details.dates.date().map(ContentDate::instant),
        ) {
            (ContentStatus::Published | ContentStatus::Scheduled, Some(instant)) => {
                Self::From(instant)
            }
            (ContentStatus::Published, None) => Self::Always,
            _ => Self::Never,
        }
    }

    /// The later of the two: a page is visible only when it and every page above it are, so a
    /// page's value is its own, later than its parent's.
    ///
    /// ```
    /// use domain::content::VisibleFrom;
    ///
    /// assert_eq!(VisibleFrom::Always.later(VisibleFrom::Never), VisibleFrom::Never);
    /// ```
    #[must_use]
    pub fn later(self, other: Self) -> Self {
        self.max(other)
    }

    /// Whether visitors see the item at `moment`: from `From`'s instant on, that instant included.
    #[must_use]
    pub fn at(self, moment: Timestamp) -> bool {
        match self {
            Self::Always => true,
            Self::From(instant) => instant <= moment,
            Self::Never => false,
        }
    }

    /// The instant of `From`.
    #[must_use]
    pub const fn instant(self) -> Option<Timestamp> {
        match self {
            Self::From(instant) => Some(instant),
            Self::Always | Self::Never => None,
        }
    }
}

/// Which posts a listing takes: all of them, only the sticky ones, or only the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sticky {
    /// Every post.
    Any,
    /// Only sticky posts.
    Only,
    /// Only posts that are not sticky.
    Not,
}

impl Sticky {
    /// Whether a post whose sticky flag is `sticky` is taken.
    #[must_use]
    pub const fn takes(self, sticky: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Only => sticky,
            Self::Not => !sticky,
        }
    }
}
