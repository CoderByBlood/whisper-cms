//! What a handler of a theme can ask the host for: what was found, published content, and assets.

use serde::Serialize;

use super::{Around, Found, Item, Listing, ListingLink, MenuEntry, Request};
use crate::site::{Items, LookupError, known};
use crate::{Host, ReadError};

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

    /// What was found at the address. It is read when it is asked for.
    fn found(&self) -> Found {
        let data = read(|into| self.read_found(into)).unwrap_or_default();
        known(self, Found::from_json(&data))
    }

    /// The published item at `address`, such as `/about/`, with its body; `None` when visitors find
    /// none there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn item(&self, address: &str) -> Result<Option<Item>, LookupError> {
        self.site().at(address, true, false)
    }

    /// The same with its [text](Item::text), and without its body.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn item_text(&self, address: &str) -> Result<Option<Item>, LookupError> {
        self.site().item_text(address)
    }

    /// The item that the page shows, without its body; `None` when it shows something else.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn shown(&self) -> Result<Option<Item>, LookupError> {
        self.site().shown()
    }

    /// The same, with its [text](Item::text).
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn shown_text(&self) -> Result<Option<Item>, LookupError> {
        self.site().shown_text()
    }

    /// A page of published items; one without items when visitors know no such type or term.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn items(&self, items: &Items) -> Result<Listing, LookupError> {
        self.site().items(items)
    }

    /// The items just before and after the one at `address`, in the order of the listing of its type, where
    /// [sticky](Item::sticky) makes no difference; `None` when visitors find no post, or item of a type with
    /// dates, there.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn around(&self, address: &str) -> Result<Option<Around>, LookupError> {
        self.site().around(address)
    }

    /// The listings that visitors see: that of the posts, then those of the types that the site declares.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn listings(&self) -> Result<Vec<ListingLink>, LookupError> {
        self.site().listings()
    }

    /// The entries that the location `name` shows on this page; `None` when the theme does not declare it. Templates
    /// have them as `menus` without being asked, and without a capability.
    ///
    /// # Errors
    ///
    /// [`LookupError`].
    fn menu(&self, name: &str) -> Result<Option<Vec<MenuEntry>>, LookupError> {
        self.site().ask(&Of { menu: name })
    }

    /// The address of the theme's file `path` below `assets/`, such as `site.css`, with its version;
    /// `None` when the theme has none.
    fn asset(&self, path: &str) -> Option<String> {
        let data = read(|into| self.read_asset(path, into))?;
        String::from_utf8(data).ok()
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
