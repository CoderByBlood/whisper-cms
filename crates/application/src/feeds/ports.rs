//! The port of finished feeds (specs/031-feeds contracts/library-api.md).

use std::collections::BTreeSet;
use std::sync::Arc;

use domain::feed::{FeedFormat, Identity, in_xml};
use domain::html::PermittedHtml;
use domain::proposal::Insertion;

use super::insert::{self, Adding, FeedPlaces, Inserted};

/// What WhisperCMS gave for one answer: the identities that its feed may have, and the texts that
/// need no cleaning, as WhisperCMS made them. A feed is compared with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    feed: Identity,
    entries: BTreeSet<Identity>,
    texts: BTreeSet<Arc<str>>,
}

impl Given {
    /// What was given for the feed with the identity `feed`, before any entry.
    #[must_use]
    pub const fn new(feed: Identity) -> Self {
        Self {
            feed,
            entries: BTreeSet::new(),
            texts: BTreeSet::new(),
        }
    }

    /// Notes that the identity of an entry was given.
    pub fn give_entry(&mut self, identity: Identity) {
        self.entries.insert(identity);
    }

    /// Notes that `text` was given.
    ///
    /// ```
    /// use application::feeds::Given;
    /// use domain::address::Address;
    /// use domain::configuration::BaseAddress;
    /// use domain::feed::Identity;
    ///
    /// let site = BaseAddress::parse("https://example.com/")?;
    /// let mut given = Given::new(Identity::of_address(&site, &Address::home()));
    /// given.give_text(&"<p>Hello</p>\n".into());
    /// assert!(given.gave_text("<p>Hello</p>"));
    /// assert!(!given.gave_text("<p>Hello"));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    pub fn give_text(&mut self, text: &Arc<str>) {
        let read = in_xml(text);
        let read = read.trim();
        self.texts.insert(if read.len() == text.len() {
            Arc::clone(text)
        } else {
            read.into()
        });
    }

    /// The same with these `entries` alone.
    pub(crate) fn only(self, entries: &[Identity]) -> Self {
        Self {
            entries: entries.iter().cloned().collect(),
            ..self
        }
    }

    /// The identity of the feed.
    #[must_use]
    pub const fn feed(&self) -> &Identity {
        &self.feed
    }

    /// The identity of an entry that is written `identity`, if it was given.
    #[must_use]
    pub fn entry(&self, identity: &str) -> Option<&Identity> {
        self.entries.get(identity)
    }

    /// Whether `text`, as a reader finds it in XML, was given. Spaces around it do not count.
    #[must_use]
    pub fn gave_text(&self, text: &str) -> bool {
        self.texts.contains(text.trim())
    }
}

/// What a finished feed is checked against.
#[derive(Clone, Copy, Debug)]
pub struct FeedRules<'a> {
    /// The format that it must have.
    pub format: FeedFormat,
    /// What was given for it.
    pub given: &'a Given,
    /// The HTML that the site permits in content, and so in texts that WhisperCMS did not give.
    pub permitted: &'a PermittedHtml,
}

/// A rule for feeds that a finished one breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum FeedRule {
    /// It is larger than [`FeedLimits::FEED`](domain::feed::FeedLimits::FEED).
    #[error("a feed has at most 4 MiB")]
    Size,
    /// It is not well-formed XML with namespaces.
    #[error("the feed is not well-formed XML")]
    Xml,
    /// It says what readers do in different ways, or what could make them load something.
    #[error("a feed has no document type, no processing instruction, and no encoding but UTF-8")]
    Declaration,
    /// Its root is not that of its format.
    #[error(
        "the root of an RSS feed is `rss` with `version=\"2.0\"`, and that of an Atom feed is \
         `feed` in `http://www.w3.org/2005/Atom`"
    )]
    Root,
    /// Something is missing, or is there more than once.
    #[error("there must be exactly one `{0}` here")]
    One(&'static str),
    /// An entry of RSS has neither a title nor a description.
    #[error("an `item` needs a `title` or a `description`")]
    Titled,
    /// An entry of Atom has no author, and neither has its feed.
    #[error("an `entry` needs an `author`, its own or the feed's")]
    Author,
    /// An entry is inside something else than the feed.
    #[error("an entry stands directly in `channel` or `feed`")]
    Place,
    /// An identity that was not given for this answer, or that another entry has too.
    #[error(
        "the identity is not one that WhisperCMS gave here, or another entry has it; in RSS, \
         `guid` also needs `isPermaLink=\"false\"`"
    )]
    Identity,
    /// A date that readers of its format do not understand.
    #[error("the date is not written as the format needs it: use `rss_date` or `atom_date`")]
    Date,
    /// An address that cannot be read outside its page.
    #[error("an address in a feed is a whole one of `http`, `https`, or `mailto`")]
    Address,
    /// A text with elements of XML, or with HTML that content may not have.
    #[error(
        "the text has HTML that content may not have, an address that is not whole, or elements"
    )]
    Text,
    /// An element of XHTML, SVG, or `MathML`, or one called `script`.
    #[error("a feed has no `script` and no elements of XHTML, SVG, or MathML")]
    Foreign,
}

/// Why a finished feed is not sent, and where. It holds nothing of the feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("line {line}, column {column}: {rule}")]
pub struct FeedFault {
    /// The rule that it breaks.
    pub rule: FeedRule,
    /// The line, from 1, on which the element begins that breaks it or lacks something.
    pub line: u32,
    /// The character in that line, from 1.
    pub column: u32,
}

/// A feed that passed [`FeedMarkup::check`], which alone makes one outside tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedFeed {
    text: String,
    entries: Vec<Identity>,
    places: FeedPlaces,
}

impl CheckedFeed {
    /// The feed `text`, for the implementation of [`FeedMarkup`] that has checked it, with the
    /// identities of its entries in their order, and with its [`places`](FeedMarkup::feed_places).
    #[must_use]
    pub const fn new(text: String, entries: Vec<Identity>, places: FeedPlaces) -> Self {
        Self {
            text,
            entries,
            places,
        }
    }

    /// The feed.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The feed, to send it.
    #[must_use]
    pub fn into_text(self) -> String {
        self.text
    }

    /// Where something can be added to it.
    #[must_use]
    pub const fn places(&self) -> &FeedPlaces {
        &self.places
    }

    /// The feed, the identities of its entries, and its places.
    pub(crate) fn into_parts(self) -> (String, Vec<Identity>, FeedPlaces) {
        (self.text, self.entries, self.places)
    }

    /// The identities of its entries, in their order.
    #[must_use]
    pub fn entries(&self) -> &[Identity] {
        &self.entries
    }
}

/// Reads finished feeds. Its methods are pure: the same arguments give the same result, and nothing is
/// read or kept.
pub trait FeedMarkup {
    /// Checks the finished feed `text`: every [`FeedRule`]. The text is not changed.
    ///
    /// # Errors
    ///
    /// A [`FeedFault`] for a rule that the feed breaks; of several, any one. Whatever the text is, it
    /// takes time and memory in step with its size, and nothing else happens.
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault>;

    /// Whether [`check`](Self::check) accepts `rest`, which is what [`insert`](Self::insert) gives of a feed that
    /// was checked. Nothing else about it is wanted.
    ///
    /// # Errors
    ///
    /// As `check` gives them.
    fn check_rest(&self, rest: &str, rules: &FeedRules<'_>) -> Result<(), FeedFault> {
        self.check(rest.to_owned(), rules).map(drop)
    }

    /// Where something can be added to `feed`, which has `format` and keeps to its rules; nowhere if it does
    /// not. Each place is at a boundary of characters. The elements of a feed go before its first entry, or
    /// to its end when it has none, and those of an entry to its end.
    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces;

    /// `feed`, which keeps to its rules, with what `wanted` adds to it, in that order, and what became of
    /// each.
    fn insert(&self, feed: &str, adding: &Adding<'_>, wanted: &[&Insertion]) -> Inserted {
        adding.places.map_or_else(
            || insert::insert(feed, &self.feed_places(feed, adding.format), adding, wanted),
            |places| insert::insert(feed, places, adding, wanted),
        )
    }
}
