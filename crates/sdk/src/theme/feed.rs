//! What a theme is told of feeds (specs/031-feeds/contracts/host-interface.md).

use serde::{Deserialize, Serialize};

use super::{Html, Item, Term};
use crate::feed::Format;

/// The addresses of a feed in both formats, for a page to name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    /// In RSS, such as `/feed/`.
    pub rss: String,
    /// In Atom, such as `/feed/atom/`.
    pub atom: String,
}

/// The feed that is asked for. Every address in it is a whole one.
///
/// ```
/// use whispercms::feed::Format;
/// use whispercms::theme::{Feed, Found, Item};
///
/// let soup = Item { title: "Soup".to_owned(), ..Item::default() };
/// let feed = Feed { format: Format::Atom, items: vec![soup], ..Feed::default() };
/// let found = Found::of_feed(feed);
/// assert_eq!(found.kind(), "feed");
/// assert_eq!(found.feed().map(|feed| feed.items.len()), Some(1));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feed {
    /// Its format.
    pub format: Format,
    /// What it lists: `site` for the posts, `term`, `author`, `type`, or `address` for one of the theme's
    /// own, which has no items, title, or description.
    pub of: String,
    /// The title of what it lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it is about; the title if nobody wrote more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Html>,
    /// The address of the page with the same items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The address of the feed itself.
    #[serde(rename = "self")]
    pub own_address: String,
    /// What the feed is known by, which never changes: the `id` of a feed in Atom must be it.
    pub identity: String,
    /// When one of its items was last published or changed, if it has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    /// The type of the items, in the feed of one.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    /// The term, in the feed of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<Term>,
    /// The author, in the feed of one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The newest items, as many as the owner of the site chose.
    pub items: Vec<Item>,
}
