//! What a handler can ask the host for: what was found, published content, and assets.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Around, Found, Item, Listing, ListingLink, MenuEntry, Request};
use crate::{Host, ReadError};

/// Why a lookup gave nothing.
///
/// ```
/// use whispercms::theme::LookupError;
///
/// assert_eq!(LookupError::Denied.to_string(), "the site does not grant `read-content`");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookupError {
    /// Lookups are possible only while a route is answered.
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
            Self::NotHere => "content can be looked up only while a route is answered",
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

/// A question for a page of published items, as [`Site::items`] asks it.
///
/// Only one of a term, an author, a date, what is below an item, and fields can be asked for; the host refuses more, and
/// ends the call.
///
/// ```
/// use whispercms::theme::{Items, Test};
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

    /// `count` on a page: at most 100, or 20 with bodies. Without it there are as many as on the
    /// site's own listings.
    #[must_use]
    pub fn per_page(mut self, count: u8) -> Self {
        self.per_page = Some(count);
        self
    }

    /// With their bodies.
    #[must_use]
    pub fn with_bodies(mut self) -> Self {
        self.bodies = true;
        self
    }
}

/// A value that a field is compared with.
///
/// ```
/// use whispercms::theme::Compared;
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

/// The question for what a location has.
#[derive(Serialize)]
struct Of<'a> {
    menu: &'a str,
}

/// What a handler of a theme can ask of the host. In a native test it is a
/// [`Recorder`](crate::Recorder).
///
/// ```
/// use whispercms::Recorder;
/// use whispercms::theme::{Found, Item, Items, Site};
///
/// let soup = Item { title: "Soup".to_owned(), ..Item::default() };
/// let site = Recorder::new()
///     .with_found(&Found::of_item("page", soup.clone()))
///     .with_items("recipes", vec![soup]);
/// assert_eq!(site.found().kind(), "page");
/// assert_eq!(site.items(&Items::of("recipes")).map(|list| list.total), Ok(1));
/// assert_eq!(site.asset("site.css"), None);
/// ```
pub trait Site: Host {
    /// `whispercms:theme.request`: copies the data of the request into `into`, if it is large
    /// enough, and returns its length either way; `-1` when no route is answered.
    fn read_request(&self, into: &mut [u8]) -> i32;

    /// `whispercms:theme.found`: does so with what was found at the address.
    fn read_found(&self, into: &mut [u8]) -> i32;

    /// `whispercms:theme.asset`: does so with the address of the asset `name`; `-3` when there is
    /// none.
    fn read_asset(&self, name: &str, into: &mut [u8]) -> i32;

    /// `whispercms:theme.answer`: takes the answer; the last one counts.
    fn answer(&self, answer: &[u8]) -> i32;

    /// `whispercms:content.find`: asks a lookup, and returns the length of what it gives; `-2` when
    /// the site does not grant `read-content`, and `-3` after too many.
    fn find(&self, lookup: &[u8]) -> i32;

    /// `whispercms:content.read`: copies what the last lookup gave into `into`, if it is large
    /// enough.
    fn read_lookup(&self, into: &mut [u8]) -> i32;

    /// What was found at the address. It is read when it is asked for.
    fn found(&self) -> Found {
        let data = read(|into| self.read_found(into)).unwrap_or_default();
        let found = Found::from_json(&data);
        self.known(found)
    }

    /// The published item at `address`, such as `/about/`, with its body; `None` when visitors find
    /// none there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn item(&self, address: &str) -> Result<Option<Item>, LookupError> {
        let at = At {
            item: address,
            body: true,
        };
        let data = self.look_up(&super::json(&at))?;
        let item = serde_json::from_slice(&data);
        Ok(self.known(item))
    }

    /// A page of published items; one without items when visitors know no such type or term.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn items(&self, items: &Items) -> Result<Listing, LookupError> {
        let data = self.look_up(&super::json(items))?;
        let listing: Result<Option<Listing>, _> = serde_json::from_slice(&data);
        Ok(self.known(listing).unwrap_or_default())
    }

    /// The items just before and after the one at `address`, in the order of the listing of its type, where
    /// [sticky](Item::sticky) makes no difference; `None` when visitors find no post, or item of a type with
    /// dates, there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn around(&self, address: &str) -> Result<Option<Around>, LookupError> {
        let data = self.look_up(&super::json(&Beside { around: address }))?;
        let around = serde_json::from_slice(&data);
        Ok(self.known(around))
    }

    /// The listings that visitors see: that of the posts, then those of the types that the site declares.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn listings(&self) -> Result<Vec<ListingLink>, LookupError> {
        let data = self.look_up(&super::json(&All { listings: true }))?;
        let listings = serde_json::from_slice(&data);
        Ok(self.known(listings))
    }

    /// The entries that the location `name` shows on this page; `None` when the theme does not declare it. Templates
    /// have them as `menus` without being asked, and without a capability.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn menu(&self, name: &str) -> Result<Option<Vec<MenuEntry>>, LookupError> {
        let data = self.look_up(&super::json(&Of { menu: name }))?;
        let entries = serde_json::from_slice(&data);
        Ok(self.known(entries))
    }

    /// The address of the theme's file `path` below `assets/`, such as `site.css`, with its version;
    /// `None` when the theme has none.
    fn asset(&self, path: &str) -> Option<String> {
        let data = read(|into| self.read_asset(path, into))?;
        String::from_utf8(data).ok()
    }

    /// What the host gives for `lookup`.
    #[doc(hidden)]
    fn look_up(&self, lookup: &[u8]) -> Result<Vec<u8>, LookupError> {
        let length = self.find(lookup);
        let capacity = usize::try_from(length).map_err(|_| match length {
            -2 => LookupError::Denied,
            -3 => LookupError::TooMany,
            -4 => LookupError::NoSearch,
            -5 => LookupError::Busy,
            _ => LookupError::NotHere,
        })?;
        Ok(read_with(capacity, |into| self.read_lookup(into)).unwrap_or_default())
    }

    /// `read`, or nothing, after writing to the log that this version of the SDK does not know it.
    #[doc(hidden)]
    fn known<T: Default>(&self, read: Result<T, serde_json::Error>) -> T {
        read.unwrap_or_else(|error| {
            let _ = self.error(&format!("the host's data is malformed: {error}"));
            T::default()
        })
    }
}

/// What `from` copies, asked for its length first; `None` when there is nothing.
fn read(from: impl Fn(&mut [u8]) -> i32) -> Option<Vec<u8>> {
    read_with(0, from)
}

/// As [`read`], into a buffer of `capacity` bytes first.
fn read_with(capacity: usize, from: impl Fn(&mut [u8]) -> i32) -> Option<Vec<u8>> {
    let mut data = vec![0; capacity];
    let length = usize::try_from(from(&mut data)).ok()?;
    if length > data.len() {
        data.resize(length, 0);
        // The same data has the same length.
        let _: i32 = from(&mut data);
    }
    data.truncate(length);
    Some(data)
}

/// The request that `site` is asked to answer, whose data has `capacity` bytes.
pub(super) fn request(site: &impl Site, capacity: usize) -> Result<Request, ReadError> {
    let data = read_with(capacity, |into| site.read_request(into)).ok_or(ReadError::OutOfPhase)?;
    serde_json::from_slice(&data).map_err(|error| ReadError::Malformed {
        reason: error.to_string(),
    })
}
