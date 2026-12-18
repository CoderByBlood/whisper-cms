//! The tables of the index and their keys (research R7). Every key sorts as its query needs, so
//! each query is one lookup or one range scan.

use std::fmt::Display;

use application::index::IndexError;
use domain::content::{ContentId, ContentItem, ContentKind, ContentPath, Slug};
use redb::TableDefinition;

/// The build record (`application::index::encode_build`), under [`BUILD_KEY`].
pub const BUILD: TableDefinition<&str, &[u8]> = TableDefinition::new("build");
/// Every item and its body (`application::index::encode_item`), by [`item_key`].
pub const ITEMS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("items");
/// Each post's path, by its slug.
pub const POST_SLUGS: TableDefinition<&str, &str> = TableDefinition::new("post_slugs");
/// Each page's path, by [`page_slug_key`].
pub const PAGE_SLUGS: TableDefinition<&str, &str> = TableDefinition::new("page_slugs");
/// Each post's path, by [`date_key`]: newest first, undated last.
pub const POSTS_BY_DATE: TableDefinition<&[u8], &str> = TableDefinition::new("posts_by_date");

/// The one key of [`BUILD`].
pub const BUILD_KEY: &str = "build";

/// An index that cannot be read, or a store that fails, for the reason given.
pub fn damaged(error: impl Display) -> IndexError {
    IndexError::Damaged {
        reason: error.to_string(),
    }
}

/// The key of an item: its kind's byte, then its path.
pub fn item_key(id: &ContentId) -> Vec<u8> {
    let kind = match id.kind() {
        ContentKind::Post => 0,
        ContentKind::Page => 1,
    };
    let mut key = vec![kind];
    key.extend_from_slice(id.path().as_str().as_bytes());
    key
}

/// The first key of `parent`'s children (`None`: the top): the parent's path, then a NUL, which
/// no path holds, so no grandchild's key starts the same way.
pub fn children_start(parent: Option<&ContentPath>) -> String {
    format!("{}\0", parent.map_or("", ContentPath::as_str))
}

/// The first key after `parent`'s children.
pub fn children_end(parent: Option<&ContentPath>) -> String {
    format!("{}\u{1}", parent.map_or("", ContentPath::as_str))
}

/// The key of the page with `slug` under `parent`.
pub fn page_slug_key(parent: Option<&ContentPath>, slug: &Slug) -> String {
    children_start(parent) + slug.as_str()
}

/// The key of a post in [`POSTS_BY_DATE`]: dated posts first, by their instant inverted so the
/// newest comes first, then undated ones; then the path.
pub fn date_key(item: &ContentItem) -> Vec<u8> {
    let mut key = item.details().dates.date().map_or_else(
        || vec![1],
        |date| {
            // Flipping the sign bit keeps the order of signed numbers among unsigned ones.
            let instant = date.instant().as_nanosecond().cast_unsigned() ^ (1 << 127);
            let mut key = vec![0];
            key.extend_from_slice(&(!instant).to_be_bytes());
            key
        },
    );
    key.extend_from_slice(item.path().as_str().as_bytes());
    key
}
