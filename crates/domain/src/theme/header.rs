//! The headers that a theme may set (contracts/http.md).

use super::HeaderProblem;
use crate::feed::FeedFormat;

/// The names, as they are sent, and whether one may be given more than once.
const NAMES: [(&str, bool); 10] = [
    ("cache-control", false),
    ("content-language", false),
    ("content-security-policy", false),
    ("cross-origin-opener-policy", false),
    ("link", true),
    ("permissions-policy", false),
    ("referrer-policy", false),
    ("retry-after", false),
    ("vary", true),
    ("x-robots-tag", false),
];

/// The directives of `Cache-Control`, and whether each has a number of seconds.
const DIRECTIVES: [(&str, bool); 13] = [
    ("immutable", false),
    ("max-age", true),
    ("must-revalidate", false),
    ("must-understand", false),
    ("no-cache", false),
    ("no-store", false),
    ("no-transform", false),
    ("private", false),
    ("proxy-revalidate", false),
    ("public", false),
    ("s-maxage", true),
    ("stale-if-error", true),
    ("stale-while-revalidate", true),
];

/// The headers that every page of a theme has, but for `Cache-Control` when the theme sets it: what
/// they hold a page to, a theme's own `Content-Security-Policy` beside them can only make stricter
/// (contracts/http.md).
pub const PAGE_HEADERS: [(&str, &str); 3] = [
    ("content-type", "text/html; charset=utf-8"),
    ("cache-control", "no-cache"),
    (
        "content-security-policy",
        "base-uri 'none'; object-src 'none'; frame-ancestors 'self'",
    ),
];

/// The headers that every feed has, but for `Cache-Control` when an extension sets it. A browser runs
/// nothing of a feed and loads nothing for it (specs/031-feeds research R14).
#[must_use]
pub const fn feed_headers(format: FeedFormat) -> [(&'static str, &'static str); 3] {
    [
        ("content-type", format.media_type()),
        ("cache-control", "no-cache"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'; sandbox",
        ),
    ]
}

/// A header that a theme sets: one of a fixed list, with a value of 1 to [`PageHeader::VALUE`]
/// visible ASCII characters and spaces, neither first nor last a space.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageHeader {
    name: &'static str,
    value: String,
}

impl PageHeader {
    /// The most characters of a value.
    pub const VALUE: usize = 4_096;

    /// Checks a header. Its name may be in any case.
    ///
    /// ```
    /// use domain::theme::{HeaderProblem, PageHeader};
    ///
    /// let header = PageHeader::new("Cache-Control", "public, max-age=300").unwrap();
    /// assert_eq!((header.name(), header.value()), ("cache-control", "public, max-age=300"));
    /// assert_eq!(PageHeader::new("Set-Cookie", "a=b"), Err(HeaderProblem::Name));
    /// ```
    ///
    /// # Errors
    ///
    /// [`HeaderProblem::Name`], [`HeaderProblem::Value`], and [`HeaderProblem::Directive`].
    pub fn new(name: &str, value: &str) -> Result<Self, HeaderProblem> {
        let name = Self::names()
            .find(|one| one.eq_ignore_ascii_case(name))
            .ok_or(HeaderProblem::Name)?;
        check_value(name, value).map(|()| Self {
            name,
            value: value.to_owned(),
        })
    }

    /// The names of the headers that a theme may set, in lower case and in order.
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMES.iter().map(|(name, _)| *name)
    }

    /// Its name, in lower case.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Its value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Whether a page may have several of the same name.
    #[must_use]
    pub fn repeats(&self) -> bool {
        NAMES.contains(&(self.name, true))
    }
}

/// Checks the `value` of the header `name`, which is in lower case.
pub(crate) fn check_value(name: &str, value: &str) -> Result<(), HeaderProblem> {
    let good = !value.is_empty()
        && value.len() <= PageHeader::VALUE
        && value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        && value.trim() == value;
    if !good {
        Err(HeaderProblem::Value)
    } else if name == "cache-control" && !value.split(',').all(|one| directive(one.trim())) {
        Err(HeaderProblem::Directive)
    } else {
        Ok(())
    }
}

/// Whether `text` is a known directive of `Cache-Control`.
fn directive(text: &str) -> bool {
    let (name, seconds) = text
        .split_once('=')
        .map_or((text, None), |(name, seconds)| (name, Some(seconds)));
    let number = |text: &str| {
        (1..=10).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    DIRECTIVES.iter().any(|(known, takes)| {
        known.eq_ignore_ascii_case(name)
            && *takes == seconds.is_some()
            && seconds.is_none_or(number)
    })
}
