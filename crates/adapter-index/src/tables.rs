//! The tables of the index and their keys (research R7). Every key sorts as its query needs, so
//! each query is one lookup or one range scan.

use std::fmt::Display;

use application::index::{IndexError, IndexedItem, sort_bytes};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, FieldValue, Slug, TaxonomySlug, TermId,
    VisibleFrom,
};
use domain::policy::IdentityName;
use jiff::Timestamp;
use redb::TableDefinition;

/// The build record (`application::index::encode_build`), under [`BUILD_KEY`].
pub const BUILD: TableDefinition<&str, &[u8]> = TableDefinition::new("build");
/// Every item and its body (`application::index::encode_item`), by [`item_key`].
pub const ITEMS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("items");
/// Each item's path, by [`slug_key`]: a dated kind's items as if at the top of their kind.
pub const SLUGS: TableDefinition<&str, &str> = TableDefinition::new("slugs");
/// Each dated item's path, by [`date_key`]: its kind's newest first, undated last.
pub const BY_DATE: TableDefinition<&[u8], &str> = TableDefinition::new("by_date");
/// Each sticky dated item visible at some moment, by [`order_key`] (specs/011-publishing-states
/// research R4), with [`order_value`]; drafts and private items are never in it.
pub const STICKY: TableDefinition<&[u8], &[u8]> = TableDefinition::new("sticky");
/// Every other item visible at some moment, by [`order_key`], with [`order_value`]: a dated
/// kind's newest first, a hierarchical kind's by path (specs/013-custom-content-types research
/// R8).
pub const KIND_ORDER: TableDefinition<&[u8], &[u8]> = TableDefinition::new("kind_order");
/// Every item visible from an instant, of any kind, by [`schedule_key`].
pub const SCHEDULE: TableDefinition<&[u8], ()> = TableDefinition::new("schedule");

/// Every term (`application::index::encode_term`), by [`term_key`]: a taxonomy's terms in path
/// order (specs/012-taxonomies research R5).
pub const TERMS: TableDefinition<&str, &[u8]> = TableDefinition::new("terms");
/// Each term's number, by [`term_key`]: its position among all terms, given at the commit.
pub const TERM_NUMBERS: TableDefinition<&str, u32> = TableDefinition::new("term_numbers");
/// The items visible at some moment under each term they hold and each ancestor of them, up to
/// [`ARCHIVE_ROW`] to a row in their kind's order, by [`archive_key`], each with its
/// [`archive_entry`]. A row for each entry would add several for every item to a rebuild
/// (specs/012-taxonomies SC-003).
pub const ARCHIVE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("archive");

/// The rows of every item visible at some moment for queries by field
/// (specs/013-custom-content-types research R8): for each of its kind's queryable fields, one
/// row by [`field_key`] for each value it has (each value of a list once), or one without a
/// value; and one row by [`all_key`] in its kind's order. Every row's value is [`field_row`].
pub const FIELD_VALUES: TableDefinition<&[u8], &[u8]> = TableDefinition::new("field_values");

/// What each stored address names (`application::index::encode_target`), by its
/// `AddressKey` (specs/014-permalinks-url-resolution research R4).
pub const ADDRESSES: TableDefinition<&str, &[u8]> = TableDefinition::new("addresses");
/// The redirects from each address that has any (`application::index::encode_redirect`), by its
/// `AddressKey` (specs/015-redirects research R7).
pub const REDIRECTS: TableDefinition<&str, &[u8]> = TableDefinition::new("redirects");
/// Each dated item visible at some moment, by [`author_key`]: each author's items of each kind,
/// newest first (specs/014-permalinks-url-resolution data-model.md).
pub const AUTHOR_ITEMS: TableDefinition<&[u8], ()> = TableDefinition::new("author_items");

/// The most items in one row of [`ARCHIVE`]: enough that a term's rows are few, and few enough
/// that the first page of an archive reads little more than it shows.
pub const ARCHIVE_ROW: usize = 64;

/// The number of the rows of every item in [`FIELD_VALUES`], above every field's, 0–7.
const ALL: u8 = 0xFF;

/// The one key of [`BUILD`].
pub const BUILD_KEY: &str = "build";

/// An index that cannot be read, or a store that fails, for the reason given.
pub fn damaged(error: impl Display) -> IndexError {
    IndexError::Damaged {
        reason: error.to_string(),
    }
}

/// The first bytes of every key of `kind`'s items: its folder name, then a NUL, which no folder
/// name, path, or slug holds, so no kind's keys start as another's do.
fn kind_prefix(kind: ContentKind) -> Vec<u8> {
    let mut key = kind.folder().as_bytes().to_vec();
    key.push(0);
    key
}

/// The first key of `kind`'s items in a table keyed by [`kind_prefix`], and the first key after
/// them.
pub fn kind_range(kind: ContentKind) -> (Vec<u8>, Vec<u8>) {
    let start = kind_prefix(kind);
    let mut end = kind.folder().as_bytes().to_vec();
    end.push(1);
    (start, end)
}

/// The key of an item: its kind's prefix, then its path.
pub fn item_key(id: &ContentId) -> Vec<u8> {
    let mut key = kind_prefix(id.kind());
    key.extend_from_slice(id.path().as_str().as_bytes());
    key
}

/// The first key of the children of `parent` (`None`: the top) among `kind`'s items: the kind,
/// the parent's path, then a NUL, so no grandchild's key starts the same way.
pub fn children_start(kind: ContentKind, parent: Option<&ContentPath>) -> String {
    format!(
        "{}\0{}\0",
        kind.folder(),
        parent.map_or("", ContentPath::as_str)
    )
}

/// The first key after the children of `parent` among `kind`'s items.
pub fn children_end(kind: ContentKind, parent: Option<&ContentPath>) -> String {
    format!(
        "{}\0{}\u{1}",
        kind.folder(),
        parent.map_or("", ContentPath::as_str)
    )
}

/// The key of `kind`'s item with `slug` under `parent`.
pub fn slug_key(kind: ContentKind, parent: Option<&ContentPath>, slug: &Slug) -> String {
    children_start(kind, parent) + slug.as_str()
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

/// The key of a dated item in [`BY_DATE`]: its kind's prefix; dated items first, by their
/// instant inverted so the newest comes first, then undated ones; then the path.
pub fn date_key(item: &ContentItem) -> Vec<u8> {
    let mut key = kind_prefix(item.kind());
    match item.details().dates.date() {
        Some(date) => {
            key.push(0);
            key.extend_from_slice(&descending(date.instant()));
        }
        None => key.push(1),
    }
    key.extend_from_slice(item.path().as_str().as_bytes());
    key
}

/// The instant from which an item visible at some moment is: `Always` as the first instant.
fn visible_instant(visible: VisibleFrom) -> Timestamp {
    visible.instant().unwrap_or(Timestamp::MIN)
}

/// The order of `indexed` among its kind's visible items: for a dated kind the instant it becomes
/// visible, newest first, then its path; for a hierarchical kind its path.
fn order(indexed: &IndexedItem) -> Vec<u8> {
    let mut key = match indexed.item {
        ContentItem::Post(_) => descending(visible_instant(indexed.visible_from)).to_vec(),
        ContentItem::Page(_) => Vec::new(),
    };
    key.extend_from_slice(indexed.item.path().as_str().as_bytes());
    key
}

/// The key of `indexed` in [`STICKY`] or [`KIND_ORDER`]: its kind's prefix, then its order.
pub fn order_key(indexed: &IndexedItem) -> Vec<u8> {
    let mut key = kind_prefix(indexed.item.kind());
    key.extend_from_slice(&order(indexed));
    key
}

/// The value of `indexed` in [`STICKY`] and [`KIND_ORDER`]: the instant it becomes visible,
/// oldest first.
pub fn order_value(indexed: &IndexedItem) -> Vec<u8> {
    ascending(visible_instant(indexed.visible_from))
        .to_be_bytes()
        .to_vec()
}

/// The first key of `kind`'s items in [`STICKY`] or [`KIND_ORDER`] that may be visible at
/// `moment`: for a dated kind those visible from `moment` or earlier come at and after it.
pub fn order_start(kind: ContentKind, dated: bool, moment: Timestamp) -> Vec<u8> {
    let mut key = kind_prefix(kind);
    if dated {
        key.extend_from_slice(&descending(moment));
    }
    key
}

/// The bytes of a [`STICKY`] or [`KIND_ORDER`] key of the dated `kind` before the item's path.
pub fn order_path_start(kind: ContentKind) -> usize {
    kind.folder().len() + 1 + 16
}

/// The key of `indexed` among the rows of its kind's queryable field numbered `number` in
/// [`FIELD_VALUES`]: its kind's prefix, the number, then 0 and the sort bytes of `value`, or 1
/// when it has no value, so that the items without one come last; then its order, so that the
/// items with one value come in their kind's order.
pub fn field_key(number: u8, value: Option<&FieldValue>, indexed: &IndexedItem) -> Vec<u8> {
    let mut key = kind_prefix(indexed.item.kind());
    key.push(number);
    match value {
        Some(value) => {
            key.push(0);
            key.extend_from_slice(&sort_bytes(value));
        }
        None => key.push(1),
    }
    key.extend_from_slice(&order(indexed));
    key
}

/// The key of `indexed` among every item of its kind in [`FIELD_VALUES`]: its kind's prefix,
/// [`ALL`], then its order.
pub fn all_key(indexed: &IndexedItem) -> Vec<u8> {
    let mut key = kind_prefix(indexed.item.kind());
    key.push(ALL);
    key.extend_from_slice(&order(indexed));
    key
}

/// The first key of the rows of `kind`'s field numbered `number` with a value (`valued`) or
/// without, and the first key after them.
pub fn field_range(kind: ContentKind, number: u8, valued: bool) -> (Vec<u8>, Vec<u8>) {
    let marker = u8::from(!valued);
    let mut start = kind_prefix(kind);
    start.push(number);
    let mut end = start.clone();
    start.push(marker);
    end.push(marker + 1);
    (start, end)
}

/// The first key of the rows of `kind`'s field numbered `number` with `value`, and the first
/// key after them. Every key of them is the first followed by an item's order, whose first byte
/// is never 0xFF: a path starts with a byte of UTF-8, and an instant there is newest first with
/// 0x7F or 0x80.
pub fn value_range(kind: ContentKind, number: u8, value: &FieldValue) -> (Vec<u8>, Vec<u8>) {
    let mut start = kind_prefix(kind);
    start.extend_from_slice(&[number, 0]);
    start.extend_from_slice(&sort_bytes(value));
    let mut end = start.clone();
    end.push(0xFF);
    (start, end)
}

/// The first key of the rows of every item of `kind` in [`FIELD_VALUES`], and the first key
/// after them.
pub fn all_range(kind: ContentKind) -> (Vec<u8>, Vec<u8>) {
    let mut start = kind_prefix(kind);
    start.push(ALL);
    (start, kind_range(kind).1)
}

/// The value of every row of `indexed` in [`FIELD_VALUES`]: the instant it becomes visible,
/// oldest first; the length of `fields`, its queryable fields with their defaults as
/// `application::index::encode_fields` wrote them; `fields`; then its path.
pub fn field_row(indexed: &IndexedItem, fields: &[u8]) -> Vec<u8> {
    let mut value = ascending(visible_instant(indexed.visible_from))
        .to_be_bytes()
        .to_vec();
    // An item's fields are far shorter than 4 GiB: its file is at most 16 MiB (feature 09).
    let length = u32::try_from(fields.len()).unwrap_or(u32::MAX);
    value.extend_from_slice(&length.to_be_bytes());
    value.extend_from_slice(fields);
    value.extend_from_slice(indexed.item.path().as_str().as_bytes());
    value
}

/// Whether a [`FIELD_VALUES`] value's item is visible at `moment`, its fields, and its path.
pub fn field_row_parts(value: &[u8], moment: Timestamp) -> (bool, &[u8], &[u8]) {
    let (instant, rest) = value.split_at(value.len().min(16));
    let from = instant.try_into().map_or(u128::MAX, u128::from_be_bytes);
    let (length, rest) = rest.split_at(rest.len().min(4));
    let length = length.try_into().map_or(0, u32::from_be_bytes);
    let length = usize::try_from(length).unwrap_or(usize::MAX);
    let (fields, path) = rest.split_at(rest.len().min(length));
    (from <= ascending(moment), fields, path)
}

/// The first bytes of the keys of `author`'s items of `kind` in [`AUTHOR_ITEMS`]: the kind's
/// prefix, then the name and a NUL, which no identity name holds.
fn author_prefix(kind: ContentKind, author: &IdentityName) -> Vec<u8> {
    let mut key = kind_prefix(kind);
    key.extend_from_slice(author.as_str().as_bytes());
    key.push(0);
    key
}

/// The key of a dated `indexed` in [`AUTHOR_ITEMS`]: its author's prefix, then its order.
pub fn author_key(indexed: &IndexedItem) -> Vec<u8> {
    let mut key = author_prefix(indexed.item.kind(), &indexed.item.details().author);
    key.extend_from_slice(&order(indexed));
    key
}

/// The first key of `author`'s items of `kind` visible at `moment`, the first key after all of
/// them, and the bytes of each key before its item's path.
pub fn author_range(
    kind: ContentKind,
    author: &IdentityName,
    moment: Timestamp,
) -> (Vec<u8>, Vec<u8>, usize) {
    let prefix = author_prefix(kind, author);
    let path_start = prefix.len() + 16;
    let mut start = prefix.clone();
    start.extend_from_slice(&descending(moment));
    let mut end = prefix;
    end.push(0xFF);
    (start, end, path_start)
}

/// The first key of `kind`'s items in [`STICKY`] or [`KIND_ORDER`] visible at `moment` that
/// became visible at an instant in `[from, until)`, and the first key after them. A path's UTF-8
/// never holds 0xFF, so a key ending in it comes after every key of its instant; an item visible
/// always is keyed at the first instant, which no range from a later instant takes in.
pub fn between_range(
    kind: ContentKind,
    moment: Timestamp,
    from: Timestamp,
    until: Timestamp,
) -> (Vec<u8>, Vec<u8>) {
    let after = |instant: Timestamp| {
        let mut key = kind_prefix(kind);
        key.extend_from_slice(&descending(instant));
        key.push(0xFF);
        key
    };
    let start = after(until).max(order_start(kind, true, moment));
    let end = if from == Timestamp::MIN {
        order_start(kind, true, from)
    } else {
        after(from)
    };
    (start, end)
}

/// The key of an item visible from `instant` in [`SCHEDULE`]: the instant, oldest first, then
/// the item's key.
pub fn schedule_key(instant: Timestamp, id: &ContentId) -> Vec<u8> {
    let mut key = ascending(instant).to_be_bytes().to_vec();
    key.extend_from_slice(&item_key(id));
    key
}

/// The first key of the items visible from after `after`: after every key of `after` itself,
/// whose item keys start with a folder name, which holds no byte above 0x7F.
pub fn schedule_after(after: Timestamp) -> Vec<u8> {
    let mut key = ascending(after).to_be_bytes().to_vec();
    key.push(0xFF);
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

/// The first key of the items of `kind` under the term numbered `number` that may be visible at
/// `moment`, and the first key after every item of `kind` under it.
pub fn archive_range(
    number: u32,
    kind: ContentKind,
    dated: bool,
    moment: Timestamp,
) -> (Vec<u8>, Vec<u8>) {
    let mut start = number.to_be_bytes().to_vec();
    start.extend_from_slice(&order_start(kind, dated, moment));
    let mut end = number.to_be_bytes().to_vec();
    end.extend_from_slice(&kind_range(kind).1);
    (start, end)
}

/// The key of a row of [`ARCHIVE`] of the term numbered `number`: the number, then the
/// [`order_key`] of the row's last item. The rows from a key on are thus those with an item at or
/// after it, the first of them perhaps with items before it too. Hierarchical items come by path
/// (spec Assumptions).
pub fn archive_key(number: u32, last: &[u8]) -> Vec<u8> {
    let mut key = number.to_be_bytes().to_vec();
    key.extend_from_slice(last);
    key
}

/// The entry of `indexed` in the rows of [`ARCHIVE`]: the instant it becomes visible, oldest
/// first; how many terms it holds with their ancestors, and the length of its path, four bytes
/// each; the terms' `numbers`, ascending, four bytes each; then its path.
pub fn archive_entry(indexed: &IndexedItem, numbers: &[u32]) -> Vec<u8> {
    let path = indexed.item.path().as_str().as_bytes();
    // A path and an item's terms are far fewer than 2^32: its file is at most 16 MiB.
    let length = |length: usize| u32::try_from(length).unwrap_or(u32::MAX).to_be_bytes();
    let mut entry = ascending(visible_instant(indexed.visible_from))
        .to_be_bytes()
        .to_vec();
    entry.extend_from_slice(&length(numbers.len()));
    entry.extend_from_slice(&length(path.len()));
    for number in numbers {
        entry.extend_from_slice(&number.to_be_bytes());
    }
    entry.extend_from_slice(path);
    entry
}

/// One item of a row of [`ARCHIVE`].
pub struct Archived<'a> {
    /// The instant it becomes visible, as [`ascending`] writes it.
    from: u128,
    numbers: &'a [[u8; 4]],
    /// Its path.
    pub path: &'a [u8],
}

impl Archived<'_> {
    /// Whether it is visible at `moment`.
    pub fn visible(&self, moment: Timestamp) -> bool {
        self.from <= ascending(moment)
    }

    /// Whether it holds the term numbered `number` or a term below it.
    pub fn holds(&self, number: u32) -> bool {
        // Big-endian bytes sort as their numbers do.
        self.numbers.binary_search(&number.to_be_bytes()).is_ok()
    }
}

/// The items of a row of [`ARCHIVE`], in their kind's order.
pub fn archived(mut row: &[u8]) -> impl Iterator<Item = Archived<'_>> {
    std::iter::from_fn(move || {
        let (instant, rest) = row.split_first_chunk::<16>()?;
        let length = |bytes: &[u8]| {
            bytes
                .first_chunk::<4>()
                .and_then(|bytes| usize::try_from(u32::from_be_bytes(*bytes)).ok())
                .unwrap_or(0)
        };
        let (held, rest) = rest.split_at(rest.len().min(4));
        let (path, rest) = rest.split_at(rest.len().min(4));
        let (numbers, rest) = rest.split_at(rest.len().min(length(held).saturating_mul(4)));
        let (path, rest) = rest.split_at(rest.len().min(length(path)));
        row = rest;
        Some(Archived {
            from: u128::from_be_bytes(*instant),
            numbers: numbers.as_chunks().0,
            path,
        })
    })
}
