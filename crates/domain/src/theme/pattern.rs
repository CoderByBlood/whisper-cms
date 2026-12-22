//! The addresses of a theme's own (research R3).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::RouteProblem;
use crate::address::{Address, Addresses, RequestPath, Reserved};

/// The first segments of addresses that are the host's, as keys write them.
const RESERVED: [&str; 2] = ["_whisper", "assets"];

/// The most characters of a name.
const NAME: usize = 32;

/// One segment of a pattern.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Part {
    /// This text, compared as addresses are.
    Literal(String),
    /// Any one segment, known by this name.
    Name(String),
}

/// An address of a theme's own, such as `/projects/{name}/`: 1 to [`RoutePattern::SEGMENTS`]
/// segments, each a literal or a name for any one segment. No name occurs twice, and none is below
/// `/_whisper/` or `/assets/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoutePattern(Vec<Part>);

/// A request that a [`RoutePattern`] matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matched {
    /// The segments that have a name, decoded, by their names.
    pub segments: BTreeMap<String, String>,
    /// The address as the pattern writes it: a request that is written otherwise is redirected there.
    pub address: Address,
}

impl RoutePattern {
    /// The most segments of an address.
    pub const SEGMENTS: usize = 8;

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
        let syntax = |reason| RouteProblem::Syntax { reason };
        let inner = text
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'))
            .ok_or_else(|| syntax("an address must begin and end with `/`"))?;
        let parts = inner.split('/').map(part).collect::<Result<Vec<_>, _>>()?;
        if parts.len() > Self::SEGMENTS {
            return Err(syntax("an address may have at most 8 segments"));
        }
        let names: Vec<&str> = parts.iter().filter_map(Part::name).collect();
        if names.iter().collect::<BTreeSet<_>>().len() < names.len() {
            return Err(syntax("a name may occur only once in an address"));
        }
        let reserved = parts
            .first()
            .and_then(Part::folded)
            .is_some_and(|first| RESERVED.contains(&first.as_str()));
        if reserved {
            Err(RouteProblem::Reserved)
        } else {
            Ok(Self(parts))
        }
    }

    /// Whether `request` is at such an address, and what its named segments are.
    ///
    /// ```
    /// use domain::address::{Address, RequestPath};
    /// use domain::theme::RoutePattern;
    ///
    /// let pattern = RoutePattern::parse("/projects/{name}/").unwrap();
    /// let request = RequestPath::of(&Address::new(["Projects", "boat"]).unwrap(), true);
    /// let matched = pattern.matches(&request).unwrap();
    /// assert_eq!(matched.segments.get("name").map(String::as_str), Some("boat"));
    /// assert_eq!(matched.address.to_string(), "/projects/boat/");
    /// ```
    #[must_use]
    pub fn matches(&self, request: &RequestPath) -> Option<Matched> {
        self.matches_segments(request.segments())
    }

    /// As [`Self::matches`], for an address of the site.
    #[must_use]
    pub fn covers(&self, address: &Address) -> bool {
        self.matches_segments(address.segments()).is_some()
    }

    fn matches_segments(&self, asked: &[String]) -> Option<Matched> {
        let fits = self.0.len() == asked.len()
            && self.0.iter().zip(asked).all(|(part, asked)| {
                part.folded()
                    .is_none_or(|literal| literal == crate::address::fold(asked))
            });
        fits.then(|| {
            let pairs = || self.0.iter().zip(asked);
            Matched {
                segments: pairs()
                    .filter_map(|(part, asked)| Some((part.name()?.to_owned(), asked.clone())))
                    .collect(),
                address: Address::of(
                    pairs()
                        .map(|(part, asked)| match part {
                            Part::Literal(text) => text.clone(),
                            Part::Name(_) => asked.clone(),
                        })
                        .collect(),
                ),
            }
        })
    }

    /// The one address that it matches, if it has no named segment.
    #[must_use]
    pub fn fixed(&self) -> Option<Address> {
        let named = self.0.iter().any(|part| part.name().is_some());
        (!named).then(|| self.like(&[]))
    }

    /// The address it matches that is most like the one with `segments`: its named segments have those
    /// of the same places.
    ///
    /// ```
    /// use domain::theme::RoutePattern;
    ///
    /// let pattern = RoutePattern::parse("/projects/{name}/").unwrap();
    /// let like = |segments: [&str; 2]| pattern.like(&segments.map(str::to_owned)).to_string();
    /// assert_eq!(like(["projects", "boat"]), "/projects/boat/");
    /// assert_eq!(like(["about", "us"]), "/projects/us/");
    /// ```
    #[must_use]
    pub fn like(&self, segments: &[String]) -> Address {
        let given = segments.iter().map(Some).chain(std::iter::repeat(None));
        let parts = self.0.iter().zip(given);
        Address::of(
            parts
                .map(|(part, given)| match (part, given) {
                    (Part::Literal(text), _) => text.clone(),
                    (Part::Name(_), Some(given)) => given.clone(),
                    (Part::Name(name), None) => name.clone(),
                })
                .collect(),
        )
    }

    /// An address it matches that a site with `addresses` keeps for something else, and what for.
    #[must_use]
    pub fn reserved(&self, addresses: &Addresses<'_>) -> Option<(Address, Reserved)> {
        let examples = addresses.reserved_examples(self.0.len());
        examples.into_iter().find_map(|segments| {
            let like = self.like(&segments);
            let reserved = addresses.reserved(&like)?;
            Some((like, reserved))
        })
    }

    /// Whether there is an address that both match.
    ///
    /// ```
    /// use domain::theme::RoutePattern;
    ///
    /// let pattern = |text| RoutePattern::parse(text).unwrap();
    /// assert!(pattern("/a/{x}/").overlaps(&pattern("/{y}/b/")));
    /// assert!(!pattern("/a/{x}/").overlaps(&pattern("/b/{x}/")));
    /// ```
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(|(one, another)| {
                match (one.folded(), another.folded()) {
                    (Some(one), Some(another)) => one == another,
                    _ => true,
                }
            })
    }
}

impl fmt::Display for RoutePattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("/").and_then(|()| {
            self.0.iter().try_for_each(|part| match part {
                Part::Literal(text) => write!(f, "{text}/"),
                Part::Name(name) => write!(f, "{{{name}}}/"),
            })
        })
    }
}

impl Part {
    fn name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name),
            Self::Literal(_) => None,
        }
    }

    /// The literal as addresses are compared.
    fn folded(&self) -> Option<String> {
        match self {
            Self::Literal(text) => Some(crate::address::fold(text)),
            Self::Name(_) => None,
        }
    }
}

/// Reads one segment.
fn part(text: &str) -> Result<Part, RouteProblem> {
    let syntax = |reason| RouteProblem::Syntax { reason };
    if let Some(name) = text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    {
        let good = name.len() <= NAME
            && name.starts_with(|first: char| first.is_ascii_lowercase())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        return if good {
            Ok(Part::Name(name.to_owned()))
        } else {
            Err(syntax(
                "a name must be 1 to 32 of the letters a to z, digits, and `_`, and begin with a letter",
            ))
        };
    }
    if text.contains(['{', '}', '%', '?', '#', '\\', '"']) || text.contains(char::is_whitespace) {
        return Err(syntax(
            "a segment must be text as people read it, or one name in braces, such as `{name}`",
        ));
    }
    crate::address::checked(text)
        .map(Part::Literal)
        .map_err(|_| syntax("a segment must not be empty, `.`, or `..`"))
}
