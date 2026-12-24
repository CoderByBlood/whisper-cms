//! The addresses of a theme's own (research R3).

use std::fmt;

use super::RouteProblem;
use crate::address::{Address, Addresses, Matched, Pattern, RequestPath, Reserved};

/// The first segments of addresses that are the host's, as keys write them.
const RESERVED: [&str; 2] = ["_whisper", "assets"];

/// An address of a theme's own, such as `/projects/{name}/`: a [`Pattern`] that is not below
/// `/_whisper/` or `/assets/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoutePattern(Pattern);

impl RoutePattern {
    /// The most segments of an address.
    pub const SEGMENTS: usize = Pattern::SEGMENTS;

    /// Reads an address, which begins and ends with `/`.
    ///
    /// ```
    /// use domain::theme::RoutePattern;
    ///
    /// assert_eq!(
    ///     RoutePattern::parse("/projects/{name}/").map(|one| one.to_string()),
    ///     Ok("/projects/{name}/".to_owned())
    /// );
    /// assert!(RoutePattern::parse("/projects/{name}").is_err());
    /// assert!(RoutePattern::parse("/assets/{name}/").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`RouteProblem::Syntax`] and [`RouteProblem::Reserved`].
    pub fn parse(text: &str) -> Result<Self, RouteProblem> {
        let inner = text
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'))
            .ok_or(RouteProblem::Syntax {
                reason: "an address must begin and end with `/`",
            })?;
        let pattern = Pattern::read(inner).map_err(|reason| RouteProblem::Syntax { reason })?;
        let reserved = pattern.first();
        if reserved.is_some_and(|first| RESERVED.contains(&first.as_str())) {
            Err(RouteProblem::Reserved)
        } else {
            Ok(Self(pattern))
        }
    }

    /// Whether `request` is at such an address, and what its named segments are. A request that is
    /// written otherwise than [`Matched::address`] is redirected there.
    #[must_use]
    pub fn matches(&self, request: &RequestPath) -> Option<Matched> {
        self.0.matches(request)
    }

    /// As [`Self::matches`], for an address of the site.
    #[must_use]
    pub fn covers(&self, address: &Address) -> bool {
        self.0.covers(address)
    }

    /// The one address that it matches, if it has no named segment.
    #[must_use]
    pub fn fixed(&self) -> Option<Address> {
        self.0.fixed()
    }

    /// The address it matches that is most like the one with `segments`, as [`Pattern::like`].
    #[must_use]
    pub fn like(&self, segments: &[String]) -> Address {
        self.0.like(segments)
    }

    /// An address it matches that a site with `addresses` keeps for something else, and what for.
    #[must_use]
    pub fn reserved(&self, addresses: &Addresses<'_>) -> Option<(Address, Reserved)> {
        let examples = addresses.reserved_examples(self.0.segments());
        examples.into_iter().find_map(|segments| {
            let like = self.like(&segments);
            let reserved = addresses.reserved(&like)?;
            Some((like, reserved))
        })
    }

    /// Whether there is an address that both match.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.0.overlaps(&other.0)
    }
}

impl fmt::Display for RoutePattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/", self.0)
    }
}
