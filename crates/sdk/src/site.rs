//! The published content of a site, for plugins and themes (specs/038-sitemaps-discovery/contracts/sdk.md):
//! what [`Host::site`] gives, the questions that it asks, and the types of the answers.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::Host;
use crate::host::read_all;
use crate::sitemap::Entry;
use crate::theme::json;
pub use crate::theme::{
    Around, FieldValue, Item, Link, Listing, ListingLink, Media, Medium, Period, Term, Variant,
};

/// Why a lookup gave nothing.
///
/// ```
/// use whispercms::site::LookupError;
///
/// assert_eq!(LookupError::Denied.to_string(), "the site does not grant `read-content`");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookupError {
    /// Content can be looked up only while a request is handled, before the answer is sent.
    NotHere,
    /// The site does not grant the capability `read-content`.
    Denied,
    /// The handler asked as often as it may, or what it was given is as large as it may be.
    TooMany,
    /// It asks for words, and the site has no search.
    NoSearch,
    /// It asks for words, and too many others are searching now.
    Busy,
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotHere => "content can be looked up only while a request is handled",
            Self::Denied => "the site does not grant `read-content`",
            Self::TooMany => "the handler looked up as much as it may",
            Self::NoSearch => "the site has no search",
            Self::Busy => "too many searches run at the same time",
        })
    }
}

impl std::error::Error for LookupError {}

/// How a field is compared in a lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Test {
    /// It is the value.
    #[serde(rename = "=")]
    Is,
    /// It is the value or more.
    #[serde(rename = ">=")]
    AtLeast,
    /// It is the value or less.
    #[serde(rename = "<=")]
    AtMost,
    /// It is a list that has the value.
    #[serde(rename = "contains")]
    Contains,
}

/// A question for a page of published items, as [`Content::items`] asks it.
///
/// Only one of a term, an author, a date, what is below an item, and fields can be asked for; the host refuses more, and
/// ends the call.
///
/// ```
/// use whispercms::site::{Items, Test};
///
/// let guides = Items::of("post").term("categories", "guides").page(2).per_page(5);
/// assert_ne!(guides, Items::of("post"));
/// let cheap = Items::of("recipes").field("price", Test::AtMost, 20).ascending("price");
/// assert_ne!(cheap, Items::of("recipes"));
/// let boats = Items::all().words("wooden boats").newest();
/// assert_ne!(boats, Items::all().words("wooden boats"));
/// assert_ne!(Items::of("page").below("/about/"), Items::of("page"));
/// ```
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Items {
    #[serde(rename = "items", skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    term: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    below: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fields: Vec<(String, Test, serde_json::Value)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    order: Option<Order>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    per_page: Option<u8>,
    bodies: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    text: bool,
}

/// An order of items.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum Order {
    /// By a field, and its direction.
    Field(String, &'static str),
    /// By something that every item has.
    Named(&'static str),
}

impl Items {
    /// The items of `kind`: `post`, `page`, or a type that the site declares.
    #[must_use]
    pub fn of(kind: &str) -> Self {
        Self {
            kind: Some(kind.to_owned()),
            ..Self::all()
        }
    }

    /// The items of every kind that the site's search page finds. It needs [`Self::words`], and cannot ask
    /// for fields.
    #[must_use]
    pub const fn all() -> Self {
        Self {
            kind: None,
            words: None,
            term: None,
            author: None,
            date: None,
            below: None,
            fields: Vec::new(),
            order: None,
            page: None,
            per_page: None,
            bodies: false,
            text: false,
        }
    }

    /// Those with all of these `words`, or forms of them, as the search page finds them: the best matches
    /// first, unless they are asked for as [`Self::newest`]. Only the first 200 characters and 10 words
    /// count.
    #[must_use]
    pub fn words(mut self, words: &str) -> Self {
        self.words = Some(words.to_owned());
        self
    }

    /// The newest first, and not the best matches; only with [`Self::words`].
    #[must_use]
    pub fn newest(mut self) -> Self {
        self.order = Some(Order::Named("date"));
        self
    }

    /// Those that hold `term` of `taxonomy`, such as `guides/rust` of `categories`, or one below it.
    #[must_use]
    pub fn term(mut self, taxonomy: &str, term: &str) -> Self {
        self.term = Some(format!("{taxonomy}:{term}"));
        self
    }

    /// Those of `author`.
    #[must_use]
    pub fn author(mut self, author: &str) -> Self {
        self.author = Some(author.to_owned());
        self
    }

    /// Those of `period`: a year, a month, or a day, such as `2026-12`.
    #[must_use]
    pub fn date(mut self, period: &str) -> Self {
        self.date = Some(period.to_owned());
        self
    }

    /// Those directly below the item at `address`, such as `/about/`, or at the top for `/`. Only for pages,
    /// and for a type whose items can be below others; the host refuses it for others, and ends the call.
    /// It cannot be asked for with [`Self::words`].
    #[must_use]
    pub fn below(mut self, address: &str) -> Self {
        self.below = Some(address.to_owned());
        self
    }

    /// Those whose field `name` is as `test` says with `value`: text, a number, or a `bool`. Every
    /// condition must be met. The site must declare the field `queryable`.
    #[must_use]
    pub fn field(mut self, name: &str, test: Test, value: impl Into<Compared>) -> Self {
        self.fields.push((name.to_owned(), test, value.into().0));
        self
    }

    /// The least value of the field `name` first.
    #[must_use]
    pub fn ascending(mut self, name: &str) -> Self {
        self.order = Some(Order::Field(name.to_owned(), "ascending"));
        self
    }

    /// The greatest value of the field `name` first.
    #[must_use]
    pub fn descending(mut self, name: &str) -> Self {
        self.order = Some(Order::Field(name.to_owned(), "descending"));
        self
    }

    /// Page `page` of them, from 1.
    #[must_use]
    pub fn page(mut self, page: u32) -> Self {
        self.page = Some(page);
        self
    }

    /// `count` on a page: at most 100, or 20 with bodies or texts. Without it there are as many as on the
    /// site's own listings.
    #[must_use]
    pub fn per_page(mut self, count: u8) -> Self {
        self.per_page = Some(count);
        self
    }

    /// With their bodies. Only a theme can ask for them: for a plugin the host refuses it, and ends the call.
    #[must_use]
    pub fn with_bodies(mut self) -> Self {
        self.bodies = true;
        self
    }

    /// With their [texts](Item::text).
    #[must_use]
    pub fn with_text(mut self) -> Self {
        self.text = true;
        self
    }
}

/// A value that a field is compared with.
///
/// ```
/// use whispercms::site::Compared;
///
/// assert_eq!(Compared::from(20), Compared::from(20_i64));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Compared(serde_json::Value);

macro_rules! compared {
    ($($value:ty),*) => {
        $(
            impl From<$value> for Compared {
                fn from(value: $value) -> Self {
                    Self(serde_json::Value::from(value))
                }
            }
        )*
    };
}

compared!(&str, i32, i64, f64, bool);

/// The question for one item.
#[derive(Serialize)]
struct At<'a> {
    item: &'a str,
    body: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    text: bool,
}

/// The question for the item that is shown.
#[derive(Serialize)]
struct Shown<T> {
    shown: T,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    text: bool,
}

/// The page of the request.
#[derive(Serialize)]
struct Page {}

/// An entry of the sitemap, by its number.
#[derive(Serialize)]
struct OfEntry {
    entry: usize,
}

/// The question for the items around one.
#[derive(Serialize)]
struct Beside<'a> {
    around: &'a str,
}

/// The question for the listings.
#[derive(Serialize)]
struct All {
    listings: bool,
}

/// The published content of a site, for a handler: what [`Host::site`] gives. It is as visitors see it at the
/// moment of the request. In a native test it is that of a [`Recorder`](crate::Recorder).
///
/// ```
/// use whispercms::site::{Item, Items};
/// use whispercms::{Host, Recorder};
///
/// let soup = Item { title: "Soup".to_owned(), ..Item::default() };
/// let host = Recorder::new().with_item("/soup/", soup.clone()).with_items("recipes", vec![soup]);
/// assert_eq!(host.site().item("/soup/").unwrap().unwrap().title, "Soup");
/// assert_eq!(host.site().items(&Items::of("recipes")).map(|list| list.total), Ok(1));
/// assert_eq!(host.site().shown(), Ok(None));
/// ```
#[derive(Debug)]
pub struct Content<'a, H: ?Sized>(&'a H);

impl<'a, H: Host + ?Sized> Content<'a, H> {
    /// That of `host`.
    pub(crate) const fn of(host: &'a H) -> Self {
        Self(host)
    }

    /// The item that the page of this request shows; `None` when it shows something else, or before that is
    /// known, as in the handler of `request_received`.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn shown(&self) -> Result<Option<Item>, LookupError> {
        self.page(false)
    }

    /// The same, with its [text](Item::text).
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn shown_text(&self) -> Result<Option<Item>, LookupError> {
        self.page(true)
    }

    /// The item that `entry` of the sitemap leads to; `None` for something else, such as the archive of a term.
    /// Only the handler `sitemap` can ask for it.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn entry_item(&self, entry: &Entry) -> Result<Option<Item>, LookupError> {
        self.of_entry(entry, false)
    }

    /// The same, with its [text](Item::text).
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn entry_text(&self, entry: &Entry) -> Result<Option<Item>, LookupError> {
        self.of_entry(entry, true)
    }

    /// The item of `entry`, with its `text` or without.
    fn of_entry(&self, entry: &Entry, text: bool) -> Result<Option<Item>, LookupError> {
        let entry = entry.number;
        let shown = OfEntry { entry };
        self.ask(&Shown { shown, text })
    }

    /// The item of the page, with its `text` or without.
    fn page(&self, text: bool) -> Result<Option<Item>, LookupError> {
        let shown = Page {};
        self.ask(&Shown { shown, text })
    }

    /// The published item at `address`, such as `/about/`; `None` when visitors find none there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn item(&self, address: &str) -> Result<Option<Item>, LookupError> {
        self.at(address, false, false)
    }

    /// The same, with its [text](Item::text).
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn item_text(&self, address: &str) -> Result<Option<Item>, LookupError> {
        self.at(address, false, true)
    }

    /// The item at `address`, with its `body` and `text`, or without.
    pub(crate) fn at(
        &self,
        address: &str,
        body: bool,
        text: bool,
    ) -> Result<Option<Item>, LookupError> {
        let item = address;
        self.ask(&At { item, body, text })
    }

    /// A page of published items; one without items when visitors know no such type or term.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn items(&self, items: &Items) -> Result<Listing, LookupError> {
        let listing: Option<Listing> = self.ask(items)?;
        Ok(listing.unwrap_or_default())
    }

    /// The items just before and after the one at `address`, in the order of the listing of its type, where
    /// [sticky](Item::sticky) makes no difference; `None` when visitors find no post, or item of a type with
    /// dates, there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn around(&self, address: &str) -> Result<Option<Around>, LookupError> {
        self.ask(&Beside { around: address })
    }

    /// The listings that visitors see: that of the posts, then those of the types that the site declares.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    pub fn listings(&self) -> Result<Vec<ListingLink>, LookupError> {
        self.ask(&All { listings: true })
    }

    /// What the host gives for `lookup`; the default after writing to the log that this version of the SDK does
    /// not know it.
    pub(crate) fn ask<T: DeserializeOwned + Default>(
        &self,
        lookup: &impl Serialize,
    ) -> Result<T, LookupError> {
        let length = self.0.write_lookup(&json(lookup));
        let capacity = usize::try_from(length).map_err(|_| match length {
            -2 => LookupError::Denied,
            -3 => LookupError::TooMany,
            -4 => LookupError::NoSearch,
            -5 => LookupError::Busy,
            _ => LookupError::NotHere,
        })?;
        let data = read_all(capacity, |into| self.0.read_lookup(into)).unwrap_or_default();
        Ok(known(self.0, serde_json::from_slice(&data)))
    }
}

/// `read`, or nothing, after writing to the log of `host` that this version of the SDK does not know it.
pub(crate) fn known<T: Default>(
    host: &(impl Host + ?Sized),
    read: Result<T, serde_json::Error>,
) -> T {
    read.unwrap_or_else(|error| {
        let _ = host.error(&format!("the host's data is malformed: {error}"));
        T::default()
    })
}
