//! The tables of the index and their keys (research R7). Every key sorts as its query needs, so
//! each query is one lookup or one range scan.

use std::fmt::Display;

use application::index::{IndexError, IndexedItem};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, Slug, TaxonomySlug, TermId, VisibleFrom,
};
use jiff::Timestamp;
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
/// Each sticky post visible from an instant, by [`visible_key`] (specs/011-publishing-states
/// research R4); drafts and private posts are never in it.
pub const STICKY_POSTS: TableDefinition<&[u8], &str> = TableDefinition::new("sticky_posts");
/// Each other post visible from an instant, by [`visible_key`].
pub const PLAIN_POSTS: TableDefinition<&[u8], &str> = TableDefinition::new("plain_posts");
/// Every item visible from an instant, post or page, by [`schedule_key`].
pub const SCHEDULE: TableDefinition<&[u8], ()> = TableDefinition::new("schedule");

/// Every term (`application::index::encode_term`), by [`term_key`]: a taxonomy's terms in path
/// order (specs/012-taxonomies research R5).
pub const TERMS: TableDefinition<&str, &[u8]> = TableDefinition::new("terms");
/// Each term's number, by [`term_key`]: its position among all terms, given at the commit.
pub const TERM_NUMBERS: TableDefinition<&str, u32> = TableDefinition::new("term_numbers");
/// Each item visible at some moment under each term it holds and each ancestor of them, by
/// [`archive_key`], with [`archive_value`].
pub const ARCHIVE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("archive");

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

/// `instant` as a number whose order is time order: its nanoseconds from the Unix epoch, with the
/// sign bit flipped so that negative numbers sort before positive ones.
fn ascending(instant: Timestamp) -> u128 {
    instant.as_nanosecond().cast_unsigned() ^ (1 << 127)
}

/// `instant` as 16 bytes whose order is reverse time order, the newest first.
fn descending(instant: Timestamp) -> [u8; 16] {
    (!ascending(instant)).to_be_bytes()
}

/// The key of a post in [`POSTS_BY_DATE`]: dated posts first, by their instant inverted so the
/// newest comes first, then undated ones; then the path.
pub fn date_key(item: &ContentItem) -> Vec<u8> {
    let mut key = item.details().dates.date().map_or_else(
        || vec![1],
        |date| {
            let mut key = vec![0];
            key.extend_from_slice(&descending(date.instant()));
            key
        },
    );
    key.extend_from_slice(item.path().as_str().as_bytes());
    key
}

/// The key of a post visible from `instant` in [`STICKY_POSTS`] or [`PLAIN_POSTS`]: the instant,
/// newest first, then the path.
pub fn visible_key(instant: Timestamp, path: &ContentPath) -> Vec<u8> {
    let mut key = descending(instant).to_vec();
    key.extend_from_slice(path.as_str().as_bytes());
    key
}

/// The first key of the posts visible at `moment`: those visible from `moment` or earlier come
/// at and after it.
pub fn visible_at(moment: Timestamp) -> [u8; 16] {
    descending(moment)
}

/// The key of an item visible from `instant` in [`SCHEDULE`]: the instant, oldest first, then
/// the item's key.
pub fn schedule_key(instant: Timestamp, id: &ContentId) -> Vec<u8> {
    let mut key = ascending(instant).to_be_bytes().to_vec();
    key.extend_from_slice(&item_key(id));
    key
}

/// The first key of the items visible from after `after`: after every key of `after` itself,
/// whose item keys start with a kind byte of 0 or 1.
pub fn schedule_after(after: Timestamp) -> Vec<u8> {
    let mut key = ascending(after).to_be_bytes().to_vec();
    key.push(2);
    key
}

/// The instant a [`SCHEDULE`] key starts with.
pub fn scheduled_instant(key: &[u8]) -> Result<Timestamp, IndexError> {
    // Every key was written by `schedule_key`, so it has its 16 bytes.
    let bytes = key.first_chunk::<16>().copied().unwrap_or([0; 16]);
    let nanoseconds = (u128::from_be_bytes(bytes) ^ (1 << 127)).cast_signed();
    Timestamp::from_nanosecond(nanoseconds).map_err(damaged)
}

/// The key of a term in [`TERMS`] and [`TERM_NUMBERS`]: its taxonomy, a NUL, which neither a
/// taxonomy nor a path holds, then its path; so keys sort by taxonomy, then by path.
pub fn term_key(id: &TermId) -> String {
    format!("{}\0{}", id.taxonomy(), id.path())
}

/// The first key of `taxonomy`'s terms, and the first key after them.
pub fn taxonomy_range(taxonomy: &TaxonomySlug) -> (String, String) {
    (format!("{taxonomy}\0"), format!("{taxonomy}\u{1}"))
}

/// The byte of `kind` in [`ARCHIVE`] keys.
const fn kind_byte(kind: ContentKind) -> u8 {
    match kind {
        ContentKind::Post => 0,
        ContentKind::Page => 1,
    }
}

/// The first key of the items of `kind` under the term numbered `number` visible at `moment`,
/// and the first key after every item of `kind` under it.
pub fn archive_range(number: u32, kind: ContentKind, moment: Timestamp) -> (Vec<u8>, Vec<u8>) {
    let prefix = |kind: u8| {
        let mut key = number.to_be_bytes().to_vec();
        key.push(kind);
        key
    };
    let mut start = prefix(kind_byte(kind));
    if kind == ContentKind::Post {
        start.extend_from_slice(&visible_at(moment));
    }
    (start, prefix(kind_byte(kind) + 1))
}

/// The bytes of an [`ARCHIVE`] key before an item's path.
pub const fn archive_path_start(kind: ContentKind) -> usize {
    match kind {
        ContentKind::Post => 5 + 16,
        ContentKind::Page => 5,
    }
}

/// The instant from which an item visible at some moment is: `Always` as the first instant.
fn visible_instant(visible: VisibleFrom) -> Timestamp {
    visible.instant().unwrap_or(Timestamp::MIN)
}

/// The key of `indexed` under the term numbered `number` in [`ARCHIVE`]: the number, the kind's
/// byte, for a post the instant it becomes visible, newest first, then the path. Pages come by
/// path (spec Assumptions).
pub fn archive_key(number: u32, indexed: &IndexedItem) -> Vec<u8> {
    let kind = indexed.item.kind();
    let mut key = number.to_be_bytes().to_vec();
    key.push(kind_byte(kind));
    if kind == ContentKind::Post {
        key.extend_from_slice(&descending(visible_instant(indexed.visible_from)));
    }
    key.extend_from_slice(indexed.item.path().as_str().as_bytes());
    key
}

/// The value of `indexed` in [`ARCHIVE`]: the instant it becomes visible, oldest first, then the
/// numbers of the terms it holds with their ancestors, ascending, four bytes each.
pub fn archive_value(indexed: &IndexedItem, numbers: &[u32]) -> Vec<u8> {
    let mut value = ascending(visible_instant(indexed.visible_from))
        .to_be_bytes()
        .to_vec();
    for number in numbers {
        value.extend_from_slice(&number.to_be_bytes());
    }
    value
}

/// Whether an [`ARCHIVE`] value's item is visible at `moment`, and the term numbers it holds.
pub fn archived(value: &[u8], moment: Timestamp) -> (bool, impl Iterator<Item = u32> + '_) {
    let (instant, numbers) = value.split_at(value.len().min(16));
    let from = instant.try_into().map_or(u128::MAX, u128::from_be_bytes);
    let numbers = numbers
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_be_bytes);
    (from <= ascending(moment), numbers)
}
