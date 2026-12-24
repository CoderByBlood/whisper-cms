//! The part of an endpoint's address that its plugin chooses (research R3).

use std::collections::BTreeMap;
use std::fmt;

use crate::address::Pattern;
use crate::configuration::InvalidValue;

/// The path of an endpoint below the address of its plugin, such as `orders/{number}/paid`: a
/// [`Pattern`], without a `/` at either end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointPath(Pattern);

impl EndpointPath {
    /// Reads a path.
    ///
    /// ```
    /// use domain::endpoint::EndpointPath;
    ///
    /// assert!(EndpointPath::parse("orders/{number}/paid").is_ok());
    /// assert!(EndpointPath::parse("/orders/").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Pattern::parse`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        Pattern::parse(text).map(Self)
    }

    /// The named segments of `segments`, which are decoded, if this is their path.
    #[must_use]
    pub fn matches(&self, segments: &[String]) -> Option<BTreeMap<String, String>> {
        self.0
            .matches_segments(segments)
            .map(|matched| matched.segments)
    }

    /// Whether there is an address that both match.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.0.overlaps(&other.0)
    }
}

impl fmt::Display for EndpointPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
