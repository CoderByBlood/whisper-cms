//! Feeds: their formats (specs/031-feeds/contracts/sdk.md).

use serde::{Deserialize, Serialize};

/// The format of a feed.
///
/// ```
/// use whispercms::feed::Format;
///
/// assert_eq!([Format::Rss, Format::Atom].map(Format::as_str), ["rss", "atom"]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// RSS 2.0.
    #[default]
    Rss,
    /// Atom 1.0.
    Atom,
}

impl Format {
    /// Its name: `rss` or `atom`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rss => "rss",
            Self::Atom => "atom",
        }
    }
}
