//! What plugins and themes decide about the site's sitemap (specs/038-sitemaps-discovery/contracts/sdk.md): the
//! types that the handlers `sitemap` and `sitemap_additions` of [`plugin!`](crate::plugin!) and
//! [`theme!`](crate::theme!) take and give.
//!
//! WhisperCMS writes the sitemap after something changed that visitors can see, and not for a request. It asks
//! `sitemap` about each address, and `sitemap_additions` once for what is missing:
//!
//! ```
//! use whispercms::sitemap::{Addition, Entry, Kind};
//! use whispercms::{Host, Recorder};
//!
//! /// Tags are not worth an address in search results.
//! fn keep(entry: &Entry, _: &impl Host) -> bool {
//!     entry.kind != Kind::Term("tags".to_owned())
//! }
//!
//! fn more(_: &impl Host) -> Vec<Addition> {
//!     vec![Addition::at("/shop/")]
//! }
//!
//! whispercms::plugin! {
//!     sitemap: keep,
//!     sitemap_additions: more,
//! }
//!
//! let host = Recorder::new();
//! assert!(!keep(&Entry::new(Kind::Term("tags".to_owned()), "/tag/sails/"), &host));
//! assert!(keep(&Entry::new(Kind::Front, "/"), &host));
//! ```

use serde::{Deserialize, Serialize};

use crate::theme::json;
use crate::{Host, ReadError};

/// The most addresses that are given at once.
const AT_ONCE: usize = 1_000;

/// What an address of the sitemap leads to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The front page. It stays in the sitemap, whatever is said.
    Front,
    /// An item of this type: `post`, `page`, or one that the site declares. [`Content::entry_item`] gives it.
    ///
    /// [`Content::entry_item`]: crate::site::Content::entry_item
    Item(String),
    /// The listing of the items of this type.
    Listing(String),
    /// The archive of a term of this taxonomy, such as `tags`.
    Term(String),
    /// The archive of an author.
    Author,
    /// Something that a plugin added.
    Added,
    /// Something that this version of the SDK does not know.
    Other(String),
}

/// An address of the sitemap, which a handler keeps or leaves out.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Entry {
    /// What it leads to.
    pub kind: Kind,
    /// The address, such as `/2026/12/boats/`.
    pub address: String,
    /// When it changed last, such as `2026-12-26T10:00:00Z`, if the sitemap says that.
    pub changed: Option<String>,
    /// How many items it lists, if it lists some.
    pub items: Option<u64>,
    /// Its number among those that the host asks about.
    pub(crate) number: usize,
}

impl Entry {
    /// An entry for a test. To test a handler that asks for its item, give that to
    /// [`Recorder::with_shown`](crate::Recorder::with_shown).
    #[must_use]
    pub fn new(kind: Kind, address: &str) -> Self {
        Self {
            kind,
            address: address.to_owned(),
            changed: None,
            items: None,
            number: 0,
        }
    }
}

/// An address that the sitemap would not have by itself, such as one of an endpoint or of a route of a theme.
///
/// It counts only if visitors find something there. The log says how many do not count, and why.
///
/// ```
/// use whispercms::sitemap::Addition;
///
/// let shop = Addition::at("/shop/").changed("2026-12-01T00:00:00Z");
/// assert_eq!(shop.changed.as_deref(), Some("2026-12-01T00:00:00Z"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Addition {
    /// The address on this site, such as `/shop/`.
    pub address: String,
    /// When it changed last, such as `2026-12-01T00:00:00Z`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
}

impl Addition {
    /// The one at `address`, such as `/shop/`.
    #[must_use]
    pub fn at(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            changed: None,
        }
    }

    /// The same, which changed last at `moment`, such as `2026-12-01T00:00:00Z`.
    #[must_use]
    pub fn changed(mut self, moment: &str) -> Self {
        self.changed = Some(moment.to_owned());
        self
    }
}

/// The question about entries, as the host asks it.
#[derive(Deserialize)]
struct Asked {
    entries: Vec<Told>,
}

/// An entry, as the host tells of it.
#[derive(Deserialize)]
struct Told {
    kind: String,
    #[serde(rename = "type", default)]
    of: String,
    address: String,
    changed: Option<String>,
    items: Option<u64>,
}

impl Told {
    /// The entry with this `number`.
    fn entry(self, number: usize) -> Entry {
        let kind = match self.kind.as_str() {
            "front" => Kind::Front,
            "item" => Kind::Item(self.of),
            "listing" => Kind::Listing(self.of),
            "term" => Kind::Term(self.of),
            "author" => Kind::Author,
            "added" => Kind::Added,
            _ => Kind::Other(self.kind),
        };
        Entry {
            kind,
            address: self.address,
            changed: self.changed,
            items: self.items,
            number,
        }
    }
}

/// The answer to the question about entries.
#[derive(Serialize)]
struct LeavesOut {
    leave_out: Vec<usize>,
}

/// The question what to add: which part of it.
#[derive(Deserialize)]
struct Part {
    number: usize,
}

/// The answer to that question.
#[derive(Serialize)]
struct Adds<'a> {
    add: &'a [Addition],
    more: bool,
}

/// The question in `data`.
fn read<'a, T: Deserialize<'a>>(data: &'a [u8]) -> Result<T, ReadError> {
    serde_json::from_slice(data).map_err(|error| ReadError::Malformed {
        reason: error.to_string(),
    })
}

/// Tells `host` which of the entries in `data` the handler `keep` leaves out. Only the expansions of
/// [`plugin!`](crate::plugin!) and [`theme!`](crate::theme!) call it.
///
/// # Errors
///
/// [`ReadError::Malformed`] when `data` tells of no entries.
#[doc(hidden)]
pub fn decide<H: Host>(
    host: &H,
    data: &[u8],
    keep: fn(&Entry, &H) -> bool,
) -> Result<(), ReadError> {
    let asked: Asked = read(data)?;
    let entries = (0..).zip(asked.entries);
    let entries = entries.map(|(number, told)| told.entry(number));
    let left = entries.filter(|entry| !keep(entry, host));
    let leave_out: Vec<_> = left.map(|entry| entry.number).collect();
    if !leave_out.is_empty() {
        let _: i32 = host.write_sitemap(&json(&LeavesOut { leave_out }));
    }
    Ok(())
}

/// Tells `host` the part of what the handler `more` adds that `data` asks for. Only the expansions of
/// [`plugin!`](crate::plugin!) and [`theme!`](crate::theme!) call it.
///
/// # Errors
///
/// [`ReadError::Malformed`] when `data` asks for no part.
#[doc(hidden)]
pub fn gather<H: Host>(
    host: &H,
    data: &[u8],
    more: fn(&H) -> Vec<Addition>,
) -> Result<(), ReadError> {
    let Part { number } = read(data)?;
    let all = more(host);
    let mut parts = all.chunks(AT_ONCE).skip(number);
    if let Some(add) = parts.next() {
        let more = parts.next().is_some();
        let _: i32 = host.write_sitemap(&json(&Adds { add, more }));
    }
    Ok(())
}
