//! Patterns of addresses with names for some segments (specs/025-theme-runtime research R3): the
//! routes of themes and the endpoints of plugins.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::{Address, RequestPath, checked, fold};
use crate::configuration::InvalidValue;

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

/// Addresses that are written alike, such as `projects/{name}`: 1 to [`Pattern::SEGMENTS`] segments,
/// each a literal or a name for any one segment. No name occurs twice.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pattern(Vec<Part>);

/// A request that a [`Pattern`] matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matched {
    /// The segments that have a name, decoded, by their names.
    pub segments: BTreeMap<String, String>,
    /// The address as the pattern writes it.
    pub address: Address,
}

impl Pattern {
    /// The most segments of an address.
    pub const SEGMENTS: usize = 8;

    /// Reads a pattern, which has no `/` at either end.
    ///
    /// ```
    /// use domain::address::Pattern;
    ///
    /// let pattern = Pattern::parse("projects/{name}")?;
    /// assert_eq!(pattern.to_string(), "projects/{name}");
    /// assert!(Pattern::parse("projects/{name}/").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        Self::read(text).map_err(|reason| InvalidValue::Malformed { reason })
    }

    /// As [`Self::parse`], with what it must be if it is refused.
    pub(crate) fn read(text: &str) -> Result<Self, &'static str> {
        let parts = text.split('/').map(part).collect::<Result<Vec<_>, _>>()?;
        if parts.len() > Self::SEGMENTS {
            return Err("an address may have at most 8 segments");
        }
        let names: Vec<&str> = parts.iter().filter_map(Part::name).collect();
        if names.iter().collect::<BTreeSet<_>>().len() < names.len() {
            return Err("a name may occur only once in an address");
        }
        Ok(Self(parts))
    }

    /// The first segment as addresses are compared, if it is a literal.
    #[must_use]
    pub fn first(&self) -> Option<String> {
        self.0.first().and_then(Part::folded)
    }

    /// How many segments its addresses have.
    #[must_use]
    pub const fn segments(&self) -> usize {
        self.0.len()
    }

    /// Whether `request` is at such an address, and what its named segments are.
    ///
    /// ```
    /// use domain::address::{Address, Pattern, RequestPath};
    ///
    /// let pattern = Pattern::parse("projects/{name}").unwrap();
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

    /// As [`Self::matches`], for segments that are decoded.
    pub(crate) fn matches_segments(&self, asked: &[String]) -> Option<Matched> {
        let fits = self.0.len() == asked.len()
            && self.0.iter().zip(asked).all(|(part, asked)| match part {
                Part::Literal(literal) => same(literal, asked),
                Part::Name(_) => true,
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
    /// use domain::address::Pattern;
    ///
    /// let pattern = Pattern::parse("projects/{name}").unwrap();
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

    /// Whether there is an address that both match.
    ///
    /// ```
    /// use domain::address::Pattern;
    ///
    /// let pattern = |text| Pattern::parse(text).unwrap();
    /// assert!(pattern("a/{x}").overlaps(&pattern("{y}/b")));
    /// assert!(!pattern("a/{x}").overlaps(&pattern("b/{x}")));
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

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().enumerate().try_for_each(|(at, part)| {
            let between = if at == 0 { "" } else { "/" };
            match part {
                Part::Literal(text) => write!(f, "{between}{text}"),
                Part::Name(name) => write!(f, "{between}{{{name}}}"),
            }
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
            Self::Literal(text) => Some(fold(text)),
            Self::Name(_) => None,
        }
    }
}

/// Whether two segments are the same as addresses are compared. Those of ASCII only are folded where
/// they are, since every route of a theme is compared with every address that is asked for.
fn same(one: &str, another: &str) -> bool {
    if one.is_ascii() && another.is_ascii() {
        one.eq_ignore_ascii_case(another)
    } else {
        fold(one) == fold(another)
    }
}

/// Reads one segment.
fn part(text: &str) -> Result<Part, &'static str> {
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
            Err(
                "a name must be 1 to 32 of the letters a to z, digits, and `_`, and begin with a letter",
            )
        };
    }
    if text.contains(['{', '}', '%', '?', '#', '\\', '"']) || text.contains(char::is_whitespace) {
        return Err(
            "a segment must be text as people read it, or one name in braces, such as `{name}`",
        );
    }
    checked(text)
        .map(Part::Literal)
        .map_err(|_| "a segment must not be empty, `.`, or `..`")
}
