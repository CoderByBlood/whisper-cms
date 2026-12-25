//! What a feed lists, and its format.

use std::borrow::Cow;
use std::fmt;

use url::form_urlencoded;

use crate::address::Target;
use crate::content::{ContentKind, TermId, TypeSlug};
use crate::policy::IdentityName;

/// The format of a feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeedFormat {
    /// RSS 2.0.
    Rss,
    /// Atom 1.0.
    Atom,
}

impl FeedFormat {
    /// Both, in the order in which pages name them.
    pub const ALL: [Self; 2] = [Self::Rss, Self::Atom];

    /// Its name in the interfaces of extensions: `rss` or `atom`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rss => "rss",
            Self::Atom => "atom",
        }
    }

    /// The format that [`Self::as_str`] writes as `name`.
    ///
    /// ```
    /// use domain::feed::FeedFormat;
    ///
    /// assert_eq!(FeedFormat::parse("atom"), Some(FeedFormat::Atom));
    /// assert_eq!(FeedFormat::parse("json"), None);
    /// ```
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.as_str() == name)
    }

    /// The format of the feed that other systems call `name`, and whether this site calls it so too:
    /// `rss2`, `rss`, and `rdf` are all RSS.
    pub(crate) fn named(name: &str) -> Option<(Self, bool)> {
        match name {
            "atom" => Some((Self::Atom, true)),
            "rss2" | "rss" | "rdf" => Some((Self::Rss, false)),
            _ => None,
        }
    }

    /// The format of the feed that the query `query` of the front page asks for as `WordPress` writes it,
    /// with its first field `feed`, and the query without such fields; `None` when it asks for none.
    ///
    /// ```
    /// use domain::feed::FeedFormat;
    ///
    /// let (format, rest) = FeedFormat::of_query("a=1&feed=rss2&b=%26").unwrap();
    /// assert_eq!((format, rest.as_str()), (FeedFormat::Rss, "a=1&b=%26"));
    /// assert_eq!(FeedFormat::of_query("feed=json"), None);
    /// ```
    #[must_use]
    pub fn of_query(query: &str) -> Option<(Self, String)> {
        let is_feed = |(name, _): &(Cow<'_, str>, _)| name == "feed";
        let (_, value) = form_urlencoded::parse(query.as_bytes()).find(is_feed)?;
        let (format, _) = Self::named(&value)?;
        let parts = query.split('&');
        let others =
            parts.filter(|part| !form_urlencoded::parse(part.as_bytes()).any(|one| is_feed(&one)));
        let rest: Vec<&str> = others.collect();
        Some((format, rest.join("&")))
    }

    /// The media type that a feed of this format is sent with.
    #[must_use]
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Rss => "application/rss+xml; charset=utf-8",
            Self::Atom => "application/atom+xml; charset=utf-8",
        }
    }
}

impl fmt::Display for FeedFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a feed lists. A page, an item, a date archive, and the search page have no feed, so there is
/// no value for them:
///
/// ```compile_fail
/// use domain::feed::FeedOf;
///
/// let page = FeedOf::Search;
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeedOf {
    /// The posts of the site.
    Posts,
    /// The items of a type that the site declares.
    Type(TypeSlug),
    /// The items of a term.
    Term(TermId),
    /// The posts of an author.
    Author(IdentityName),
}

impl FeedOf {
    /// What the feed of `target` lists; `None` when `target` has no feed.
    ///
    /// ```
    /// use domain::address::Target;
    /// use domain::content::ContentKind;
    /// use domain::feed::FeedOf;
    ///
    /// assert_eq!(FeedOf::of(&Target::Listing(ContentKind::Post)), Some(FeedOf::Posts));
    /// assert_eq!(FeedOf::of(&Target::Search), None);
    /// ```
    #[must_use]
    pub fn of(target: &Target) -> Option<Self> {
        match target {
            Target::Listing(ContentKind::Post) => Some(Self::Posts),
            Target::Listing(ContentKind::Custom(slug)) => Some(Self::Type(*slug)),
            Target::Term(term) => Some(Self::Term(term.clone())),
            Target::Author { name, .. } => Some(Self::Author(name.clone())),
            Target::Listing(ContentKind::Page)
            | Target::Item(_)
            | Target::Date { .. }
            | Target::Search
            | Target::Feed(_) => None,
        }
    }

    /// The page that the feed belongs to.
    #[must_use]
    pub fn page(&self) -> Target {
        match self {
            Self::Posts => Target::Listing(ContentKind::Post),
            Self::Type(slug) => Target::Listing(ContentKind::Custom(*slug)),
            Self::Term(term) => Target::Term(term.clone()),
            Self::Author(name) => Target::Author {
                kind: ContentKind::Post,
                name: name.clone(),
            },
        }
    }
}

/// A feed of the site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Feed {
    /// What it lists.
    pub of: FeedOf,
    /// Its format.
    pub format: FeedFormat,
}
