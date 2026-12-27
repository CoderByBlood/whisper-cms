//! What was found at an address, and what lookups give: items, listings, and terms.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Feed, Feeds};

/// HTML of the site, such as the body of a post. It stays with the host, which puts it in its place
/// when the template is rendered: a handler can only pass it on.
///
/// ```
/// use whispercms::theme::{Answer, Html};
///
/// let body = Html::example("found.item.body");
/// let answer = Answer::page("post").with("body", &body);
/// assert_eq!(answer, Answer::page("post").value("body", "found.item.body"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Html {
    #[serde(rename = "$value")]
    path: String,
}

impl Html {
    /// The HTML that the host has at `path`, for native tests.
    #[must_use]
    pub fn example(path: &str) -> Self {
        Self {
            path: path.to_owned(),
        }
    }
}

/// An item or a page that something refers to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    /// Its title.
    pub title: String,
    /// Its address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// The value of a field that the site declares for a type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    /// True or false.
    Bool(bool),
    /// A whole number.
    Integer(i64),
    /// A number.
    Decimal(f64),
    /// Text, a choice, a date, or the address of a file or a page.
    Text(String),
    /// Several values.
    List(Vec<FieldValue>),
    /// Another item.
    Link(Link),
}

/// A term of a taxonomy, such as a category.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Term {
    /// Its taxonomy, such as `categories`; only what an archive is of has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxonomy: Option<String>,
    /// Its name for people.
    pub name: String,
    /// Its name in addresses.
    pub slug: String,
    /// Its path in its taxonomy, such as `guides/rust`.
    pub path: String,
    /// What it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The address of its archive.
    pub address: String,
    /// The terms above it, the highest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<Term>,
}

/// The period of an archive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Period {
    /// The year.
    pub year: i32,
    /// The month, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<u8>,
    /// The day, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<u8>,
}

/// A form of a picture with another width, as a service offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Variant {
    /// Where visitors get it.
    pub address: String,
    /// Its width in pixels.
    pub width: u32,
}

/// A picture, a sound, a video, or another file that an item has: one of the site, of a service, or of any address.
/// In a template, the filter `picture` makes the whole `<img>` of it.
///
/// ```
/// use whispercms::theme::Medium;
///
/// let map = Medium { name: "map.pdf".to_owned(), ..Medium::default() };
/// assert_eq!(map.address, None);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Medium {
    /// Where visitors get it; `None` while the service that has it cannot be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// What a picture shows, for those who do not see it; empty if it is decorative, and `None` for what is no
    /// picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    /// Whether a picture only decorates; `None` for what is no picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decorative: Option<bool>,
    /// What stands below it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Its name for people; that of its file if the author gave none.
    pub name: String,
    /// What it is, such as `image/jpeg`.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    /// Its size in bytes: only for a file of the site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The width of a picture in pixels, if it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Its height in pixels, if it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// The same picture in other widths, the narrowest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
}

/// What a field of the type `media` has.
///
/// ```
/// use whispercms::theme::{Media, Medium};
///
/// let one = Media::One(Box::default());
/// assert_eq!(one.all(), [Medium::default()]);
/// assert_eq!(Media::List(Vec::new()).all(), []);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Media {
    /// Several, for a field that is a list.
    List(Vec<Medium>),
    /// One.
    One(Box<Medium>),
}

impl Media {
    /// Each of them.
    #[must_use]
    pub fn all(&self) -> &[Medium] {
        match self {
            Self::List(all) => all,
            Self::One(one) => std::slice::from_ref(one),
        }
    }
}

/// A published item: a post, a page, or an item of a type that the site declares.
///
/// ```
/// use whispercms::theme::Item;
///
/// let item = Item { title: "Soup".to_owned(), ..Item::default() };
/// assert_eq!(item.image, None);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// `post`, `page`, or `item`.
    pub kind: String,
    /// `post`, `page`, or the name of its type.
    #[serde(rename = "type")]
    pub type_name: String,
    /// Its title.
    pub title: String,
    /// Its address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Its name in its address.
    pub slug: String,
    /// When it was published, such as `2026-12-21T09:00:00Z`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// When it was changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    /// Who wrote it.
    pub author: String,
    /// The address of the listing of its author, if there is one: only the item of its own page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_address: Option<String>,
    /// Its beginning, as text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Whether it is kept before others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sticky: Option<bool>,
    /// The address of its image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Its image, with its text and all that is known of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Medium>,
    /// Its gallery, which has pictures: only the item of its own page has it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gallery: Vec<Medium>,
    /// Its attachments: only the item of its own page has them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Medium>,
    /// Those of its fields that are media, with all that is known of them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub media: BTreeMap<String, Media>,
    /// The page above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Link>,
    /// All pages above it, the highest first: only the item of its own page has them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<Link>,
    /// Its terms, by taxonomy.
    pub terms: BTreeMap<String, Vec<Term>>,
    /// The fields that the site declares for its type.
    pub fields: BTreeMap<String, FieldValue>,
    /// What it is known by, which never changes, whatever its address: only for a feed, where the entry of
    /// the item must have it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// Its excerpt, or its beginning, as HTML: only for a feed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Html>,
    /// Its body: that of the item at the address, and of items that were looked up with it.
    /// For a feed, it is missing if the owner of the site chose summaries, or if the feed would be too large.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Html>,
    /// The text of its body without markup, its words one space apart, up to 64 KiB: only of what was looked up
    /// with it. It is plain text, and has to be escaped wherever it is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Whether its text is longer than that.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_cut: bool,
}

/// The page that the owner of the site chose for the latest posts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostsPage {
    /// Its title.
    pub title: String,
    /// Its address, which is that of the first page of the posts.
    pub address: String,
    /// Its body: on the first page of the posts only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Html>,
}

/// A page of items: a listing, an archive, or what a lookup gave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listing {
    /// The items.
    pub items: Vec<Item>,
    /// Which page it is, from 1.
    pub page: u32,
    /// How many pages there are.
    pub pages: u64,
    /// How many items there are on all pages.
    pub total: u64,
    /// The address of the first page, on any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    /// The address of the page before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    /// The address of the page after.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// The address of the last page, on any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// The type of the items, in a listing.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    /// The term, in an archive of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<Term>,
    /// The author, in an archive of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The period, in an archive of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<Period>,
    /// The page that has the latest posts, if the owner of the site chose one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posts_page: Option<PostsPage>,
}

/// The items just before and after one, as [`Site::around`](super::Site::around) gives them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Around {
    /// The one that was published before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub older: Option<Item>,
    /// The one that was published after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<Item>,
}

/// The name and address of a listing, as [`Site::listings`](super::Site::listings) gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListingLink {
    /// The type of its items: `post`, or the name of a declared type.
    #[serde(rename = "type")]
    pub type_name: String,
    /// The name of the type for people; that of the page where the posts are, if the owner chose one.
    pub name: String,
    /// Its address.
    pub address: String,
}

/// What was found at the address.
///
/// ```
/// use whispercms::theme::{Found, Item};
///
/// let found = Found::of_item("post", Item { title: "Soup".to_owned(), ..Item::default() });
/// assert_eq!(found.kind(), "post");
/// assert_eq!(found.item().map(|item| item.title), Some("Soup".to_owned()));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    kind: String,
    front: bool,
    search: Option<String>,
    item: Option<Item>,
    listing: Option<Listing>,
    feed: Option<Feed>,
    feeds: Option<Feeds>,
}

/// The fields that every kind of page has.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Head {
    kind: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    front: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    search: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    feeds: Option<Feeds>,
}

impl Found {
    /// What was found at the address of an item: `kind` is `post`, `page`, or `item`.
    #[must_use]
    pub fn of_item(kind: &str, item: Item) -> Self {
        Self {
            kind: kind.to_owned(),
            item: Some(item),
            ..Self::default()
        }
    }

    /// What was found at the address of a listing: `kind` is `home`, `listing`, `archive`,
    /// `author-archive`, or `date-archive`.
    #[must_use]
    pub fn of_listing(kind: &str, listing: Listing) -> Self {
        Self {
            kind: kind.to_owned(),
            listing: Some(listing),
            ..Self::default()
        }
    }

    /// What was found at the address of a feed.
    #[must_use]
    pub fn of_feed(feed: Feed) -> Self {
        Self {
            kind: "feed".to_owned(),
            feed: Some(feed),
            ..Self::default()
        }
    }

    /// The same, at the home address of the site.
    ///
    /// ```
    /// use whispercms::theme::{Found, Item};
    ///
    /// let welcome = Found::of_item("page", Item::default());
    /// assert!(!welcome.front());
    /// assert!(welcome.at_front().front());
    /// ```
    #[must_use]
    pub fn at_front(mut self) -> Self {
        self.front = true;
        self
    }

    /// The same, of which there are the feeds `feeds` too.
    ///
    /// ```
    /// use whispercms::theme::{Feeds, Found, Listing};
    ///
    /// let feeds = Feeds { rss: "/tag/wood/feed/".to_owned(), ..Feeds::default() };
    /// let found = Found::of_listing("archive", Listing::default()).with_feeds(feeds.clone());
    /// assert_eq!(found.feeds(), Some(&feeds));
    /// ```
    #[must_use]
    pub fn with_feeds(mut self, feeds: Feeds) -> Self {
        self.feeds = Some(feeds);
        self
    }

    /// What was found for `words`, what a visitor typed; `None` on a search page without a search.
    ///
    /// ```
    /// use whispercms::theme::{Found, Listing};
    ///
    /// let found = Found::of_search(Some("boats"), Listing::default());
    /// assert_eq!((found.kind(), found.search()), ("search", Some("boats")));
    /// ```
    #[must_use]
    pub fn of_search(words: Option<&str>, listing: Listing) -> Self {
        Self {
            search: words.map(str::to_owned),
            ..Self::of_listing("search", listing)
        }
    }

    /// The kind of page: `home`, `post`, `page`, `item`, `listing`, `archive`, `author-archive`,
    /// `date-archive`, `search`, `feed`, `not-found`, or `address` for an address of the theme's own.
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Whether it is the front page of the site: the latest posts, or the page that the owner chose.
    #[must_use]
    pub const fn front(&self) -> bool {
        self.front
    }

    /// What the visitor searches for, as it was typed, on the page of a search. Templates escape it, as
    /// every value.
    #[must_use]
    pub fn search(&self) -> Option<&str> {
        self.search.as_deref()
    }

    /// The item, on a page of one.
    #[must_use]
    pub fn item(self) -> Option<Item> {
        self.item
    }

    /// The listing, on a page of one.
    #[must_use]
    pub fn listing(self) -> Option<Listing> {
        self.listing
    }

    /// The feed, at the address of one.
    #[must_use]
    pub fn feed(self) -> Option<Feed> {
        self.feed
    }

    /// The addresses of the feeds of what was found: of the front page, a listing, a term, and an author, if
    /// the site has feeds.
    #[must_use]
    pub const fn feeds(&self) -> Option<&Feeds> {
        self.feeds.as_ref()
    }

    /// Reads what the host found.
    pub(super) fn from_json(data: &[u8]) -> Result<Self, serde_json::Error> {
        let Head {
            kind,
            front,
            search,
            item,
            feeds,
        } = serde_json::from_slice(data)?;
        let single = item.is_some() || ["", "not-found", "address"].contains(&kind.as_str());
        let (listing, feed) = match kind.as_str() {
            _ if single => (None, None),
            "feed" => (None, Some(serde_json::from_slice(data)?)),
            _ => (Some(serde_json::from_slice(data)?), None),
        };
        Ok(Self {
            kind,
            front,
            search,
            item,
            listing,
            feed,
            feeds,
        })
    }

    /// The data as the host would give it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn to_json(&self) -> Vec<u8> {
        let head = Head {
            kind: self.kind.clone(),
            front: self.front,
            search: self.search.clone(),
            item: self.item.clone(),
            feeds: self.feeds.clone(),
        };
        let parts = [
            serde_json::to_value(head),
            serde_json::to_value(&self.listing),
            serde_json::to_value(&self.feed),
        ];
        let fields = parts.into_iter().flatten().filter_map(|part| match part {
            serde_json::Value::Object(fields) => Some(fields),
            _ => None,
        });
        let fields: serde_json::Map<_, _> = fields.flatten().collect();
        super::json(&fields)
    }
}
