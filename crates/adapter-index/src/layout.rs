//! The fields of the index and their keys (specs/030-site-search data-model.md, *Fields of the
//! index*). Every list is a run of sorted keys, so a page of it is one range. An entry of a list
//! ends with the path of its item and from when visitors see it, so that nothing else is read for it.

use std::fmt::Display;

use application::index::{Direction, IndexError, IndexedItem, Test, sort_bytes};
use domain::address::{Address, AddressKey};
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, FieldValue, Slug, TaxonomySlug, TermId,
    VisibleFrom,
};
use domain::policy::IdentityName;
use domain::search::{Stem, Word};
use jiff::Timestamp;
use tantivy::schema::{
    FAST, Field, INDEXED, IndexRecordOption, STORED, Schema, TextFieldIndexing, TextOptions,
};

use crate::given::GIVEN;

/// The keys from the first to the second, both included.
pub type Range = (Vec<u8>, Vec<u8>);

/// The longest key that `tantivy` keeps. It drops a longer one without an error
/// (`tantivy::tokenizer::MAX_TOKEN_LEN`).
pub const LONGEST_KEY: usize = tantivy::tokenizer::MAX_TOKEN_LEN;

/// The name of [`Layout::order`].
pub const ORDER_NAME: &str = "order";

/// The names of [`Layout::since`], [`Layout::date`], [`Layout::address`], and [`Layout::length`].
pub const SINCE_NAME: &str = "since";
pub const DATE_NAME: &str = "date";
pub const ADDRESS_NAME: &str = "address";
pub const LENGTH_NAME: &str = "length";

/// The fields of a document of the index: one for each record. Those from `since` on are only for
/// items that a search can find.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// What finds the record: [`record_key`].
    pub key: Field,
    /// The record, as `application::index` encodes it, then its length ([`stored_record`]).
    pub record: Field,
    /// An entry for each list that the item is in.
    pub list: Field,
    /// What conditions ask for together: the item's terms with those above them, and its values.
    pub tag: Field,
    /// The entry of the item in the list of its kind, whose rank is a number in this column.
    pub order: Field,
    /// From when visitors see the item ([`ascending`]).
    pub since: Field,
    /// Its own date, if it has one ([`ascending`]).
    pub date: Field,
    /// Its address, then what it is ([`address_entry`]).
    pub address: Field,
    /// How many words it has.
    pub length: Field,
    /// Its words by their place, as `domain::search::Place::ALL` lists them, each at its position.
    pub words: [Field; 3],
    /// The stems of those words, one or two for each.
    pub stems: [Field; 3],
    /// Each word with the stem that it has only as it is written, with accents ([`written_as`]).
    pub written: Field,
}

/// A field of words that are given one by one, with their positions if `placed`.
fn words(placed: bool) -> TextOptions {
    let option = if placed {
        IndexRecordOption::WithFreqsAndPositions
    } else {
        IndexRecordOption::WithFreqs
    };
    let indexing = TextFieldIndexing::default()
        .set_tokenizer(GIVEN)
        .set_fieldnorms(false)
        .set_index_option(option);
    TextOptions::default().set_indexing_options(indexing)
}

impl Layout {
    /// The schema of the index, and its fields.
    pub fn new() -> (Schema, Self) {
        let mut schema = Schema::builder();
        let layout = Self {
            key: schema.add_bytes_field("key", INDEXED),
            record: schema.add_bytes_field("record", STORED),
            list: schema.add_bytes_field("list", INDEXED),
            tag: schema.add_bytes_field("tag", INDEXED),
            order: schema.add_bytes_field(ORDER_NAME, FAST),
            since: schema.add_bytes_field(SINCE_NAME, FAST),
            date: schema.add_bytes_field(DATE_NAME, FAST),
            address: schema.add_bytes_field(ADDRESS_NAME, FAST),
            length: schema.add_u64_field(LENGTH_NAME, FAST),
            words: ["title", "summary", "text"]
                .map(|name| schema.add_text_field(name, words(true))),
            stems: ["title_stems", "summary_stems", "text_stems"]
                .map(|name| schema.add_text_field(name, words(false))),
            written: schema.add_bytes_field("written", INDEXED),
        };
        (schema.build(), layout)
    }
}

/// The sorts of records, each the first byte of its keys.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum Record {
    /// The build record, of which there is one.
    Build = b'b',
    /// An item and its body, by [`item_key`].
    Item = b'i',
    /// The final HTML of an item, by [`item_key`].
    Content = b'h',
    /// A term, by [`term_key`]: a taxonomy's terms are in path order.
    Term = b't',
    /// What an address names, by its `AddressKey`.
    Address = b'a',
    /// The redirects from an address, by its `AddressKey`.
    Redirect = b'r',
}

/// The lists of the items of one kind, each the byte after the kind in its entries.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum List {
    /// Every item visible at some moment, in the kind's order.
    All = b'o',
    /// The sticky ones of a dated kind.
    Sticky = b's',
    /// The others of a dated kind.
    NotSticky = b'n',
    /// Every item of a dated kind by its own date, hidden ones too: newest first, undated last.
    Date = b'd',
    /// Every item by its parent and slug, hidden ones too.
    Slug = b'c',
    /// The items of an author, of a dated kind.
    Author = b'a',
    /// The items of a term and of the terms below it.
    Term = b't',
    /// The items by a queryable field.
    Value = b'v',
}

/// What a tag is about: the byte after the kind.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum Tag {
    /// A term that the item has, or one above such a term.
    Term = b't',
    /// A value of a queryable field.
    Value = b'v',
}

/// An index that cannot be read, for the reason given.
pub fn damaged(error: impl Display) -> IndexError {
    IndexError::Damaged {
        reason: error.to_string(),
    }
}

/// The key of a record of the sort `record`.
pub fn record_key(record: Record, key: &[u8]) -> Vec<u8> {
    [&[record as u8], key].concat()
}

/// The first bytes of what is about `kind`: its folder name, then a NUL, which no folder name, path,
/// or slug holds, so no kind's keys start as another's do.
fn kind_prefix(kind: ContentKind) -> Vec<u8> {
    [kind.folder().as_bytes(), &[0]].concat()
}

/// The key of an item: its kind, then its path.
pub fn item_key(id: &ContentId) -> Vec<u8> {
    [&kind_prefix(id.kind()), id.path().as_str().as_bytes()].concat()
}

/// The key of a term: its taxonomy, a NUL, which neither a taxonomy nor a path holds, then its
/// path. The key of its parent is the same without the last slug.
pub fn term_key(id: &TermId) -> String {
    format!("{}\0{}", id.taxonomy(), id.path())
}

/// The keys of the records of `taxonomy`'s terms.
pub fn taxonomy_range(taxonomy: &TaxonomySlug) -> Range {
    let key = |end: &str| record_key(Record::Term, format!("{taxonomy}{end}").as_bytes());
    (key("\0"), key("\u{1}"))
}

/// The keys of the records of redirects after that of the address key `after`, or of all. No address
/// key holds a NUL.
pub fn redirects_after(after: Option<&str>) -> Range {
    let start = after.map_or_default(|after| format!("{after}\0"));
    let key = |key: &[u8]| record_key(Record::Redirect, key);
    (key(start.as_bytes()), key(&[0xFF]))
}

/// What is stored of `record`: itself, then its length in four bytes. `tantivy` gives the bytes of a
/// document without a copy, and these end with those of its only stored field.
pub fn stored_record(record: &[u8]) -> Vec<u8> {
    let length = u32::try_from(record.len()).unwrap_or(u32::MAX);
    [record, &length.to_le_bytes()].concat()
}

/// Where the record of [`stored_record`] is in `document`, the bytes of its document.
pub fn record_within(document: &[u8]) -> std::ops::Range<usize> {
    let (rest, length) = document.split_last_chunk().unwrap_or((&[], &[0; 4]));
    let length = usize::try_from(u32::from_le_bytes(*length)).unwrap_or(usize::MAX);
    rest.len().saturating_sub(length)..rest.len()
}

/// The first bytes of the entries of `list` of `kind`, narrowed by `parts`.
fn list_prefix(kind: ContentKind, list: List, parts: &[&[u8]]) -> Vec<u8> {
    [&kind_prefix(kind), &[list as u8][..], &parts.concat()].concat()
}

/// The range of everything that starts with `prefix`. No entry has 0xFF after the prefix of a list:
/// there is a letter, a number of a field, or an instant, which starts with 0x7F or 0x80.
fn whole(prefix: Vec<u8>) -> Range {
    let end = [&prefix[..], &[0xFF]].concat();
    (prefix, end)
}

/// `instant` as a number whose order is time order: its nanoseconds from the Unix epoch, with the
/// sign bit flipped so that negative numbers sort before positive ones.
pub fn ascending(instant: Timestamp) -> u128 {
    instant.as_nanosecond().cast_unsigned() ^ (1 << 127)
}

/// `instant` as 16 bytes whose order is reverse time order, the newest first.
fn descending(instant: Timestamp) -> [u8; 16] {
    (!ascending(instant)).to_be_bytes()
}

/// The instant from which an item visible at some moment is: `Always` as the first instant.
pub fn visible_instant(visible: VisibleFrom) -> Timestamp {
    visible.instant().unwrap_or(Timestamp::MIN)
}

/// The end of every entry of `indexed`: its path, a NUL, so that a shorter path comes first, from
/// when visitors see it ([`ascending`]), and the length of the path. A path that is too long for its
/// length has a key that is over [`LONGEST_KEY`].
fn entry_end(indexed: &IndexedItem) -> Vec<u8> {
    let path = indexed.item.path().as_str().as_bytes();
    let from = ascending(visible_instant(indexed.visible_from)).to_be_bytes();
    let length = u16::try_from(path.len()).unwrap_or(u16::MAX).to_be_bytes();
    [path, &[0], &from, &length].concat()
}

/// The path of the item of `entry`, and from when visitors see it. Every entry was written with
/// [`entry_end`], so there are both.
pub fn entry_parts(entry: &[u8]) -> (&[u8], u128) {
    entry
        .split_last_chunk::<2>()
        .and_then(|(rest, length)| {
            rest.split_last_chunk::<16>().map(|(rest, from)| {
                let end = rest.len().saturating_sub(1);
                let start = end.saturating_sub(usize::from(u16::from_be_bytes(*length)));
                let path = rest.get(start..end).unwrap_or_default();
                (path, u128::from_be_bytes(*from))
            })
        })
        .unwrap_or_default()
}

/// The place of `indexed` in its kind's order, with [`entry_end`]: for a dated kind the instant
/// it becomes visible, newest first, then its path; for a hierarchical kind its path.
fn place(indexed: &IndexedItem) -> Vec<u8> {
    let instant = match indexed.item {
        ContentItem::Post(_) => &descending(visible_instant(indexed.visible_from))[..],
        ContentItem::Page(_) => &[],
    };
    [instant, &entry_end(indexed)].concat()
}

/// The narrowing of [`List::Slug`]: the parent's path, then a NUL, so no grandchild's entry starts
/// the same way.
fn parent_part(parent: Option<&ContentPath>) -> Vec<u8> {
    [parent.map_or("", ContentPath::as_str).as_bytes(), &[0]].concat()
}

/// The entries of `indexed` that every item has: by its slug, a dated kind's as if at the top of the
/// kind, and for a dated kind by its own date.
pub fn plain_entries(indexed: &IndexedItem) -> Vec<Vec<u8>> {
    let item = &indexed.item;
    let (kind, details, end) = (item.kind(), item.details(), entry_end(indexed));
    let slug = [details.slug.as_str().as_bytes(), &[0], &end].concat();
    let by_slug = |parent| list_prefix(kind, List::Slug, &[&parent_part(parent), &slug]);
    match item {
        ContentItem::Post(_) => {
            // Dated items first, by their instant, then the undated ones.
            let date = details.dates.date().map_or_else(
                || vec![1],
                |date| [&[0][..], &descending(date.instant())].concat(),
            );
            let by_date = list_prefix(kind, List::Date, &[&date, &end]);
            vec![by_slug(None), by_date]
        }
        ContentItem::Page(page) => vec![by_slug(page.parent())],
    }
}

/// The entry of `indexed`, an item visible at some moment, among all of its kind, and its other
/// entries in its kind's order: sticky or not and by its author for a dated kind, and for each of
/// `terms`, the keys of its terms and of those above them.
pub fn visible_entries(indexed: &IndexedItem, terms: &[&str]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let kind = indexed.item.kind();
    let place = place(indexed);
    let entry = |list, part: &[u8]| list_prefix(kind, list, &[part, &place]);
    let of_terms = terms
        .iter()
        .map(|term| entry(List::Term, &[term.as_bytes(), &[0]].concat()));
    let of_post = match &indexed.item {
        ContentItem::Post(post) => {
            let list = if post.sticky() {
                List::Sticky
            } else {
                List::NotSticky
            };
            let author = [post.details().author.as_str().as_bytes(), &[0]].concat();
            vec![entry(list, &[]), entry(List::Author, &author)]
        }
        ContentItem::Page(_) => Vec::new(),
    };
    (entry(List::All, &[]), of_terms.chain(of_post).collect())
}

/// The narrowing of [`List::Value`] by the queryable field numbered `number`, upwards or downwards.
fn value_part(number: u8, direction: Direction) -> [u8; 2] {
    [number, u8::from(direction == Direction::Descending)]
}

/// The entries of `indexed` by its queryable field numbered `number`, with `value`: upwards, and for
/// a single value downwards. Items without a value come last both ways, and those with one value in
/// their kind's order. No value's bytes start with another's, so inverted bytes are in reverse order.
pub fn value_entries(
    number: u8,
    value: Option<&FieldValue>,
    indexed: &IndexedItem,
) -> Vec<Vec<u8>> {
    let place = place(indexed);
    let entry = |direction, value: &[u8]| {
        let part = value_part(number, direction);
        list_prefix(indexed.item.kind(), List::Value, &[&part, value, &place])
    };
    let up = |value| [&[0][..], &sort_bytes(value)].concat();
    match value {
        Some(FieldValue::List(values)) => values
            .iter()
            .map(|value| entry(Direction::Ascending, &up(value)))
            .collect(),
        Some(value) => {
            let up = up(value);
            let down: Vec<u8> = [0]
                .into_iter()
                .chain(up.iter().skip(1).map(|byte| !byte))
                .collect();
            vec![
                entry(Direction::Ascending, &up),
                entry(Direction::Descending, &down),
            ]
        }
        None => vec![
            entry(Direction::Ascending, &[1]),
            entry(Direction::Descending, &[1]),
        ],
    }
}

/// Every item of `kind` visible at some moment.
pub fn all_range(kind: ContentKind) -> Range {
    whole(list_prefix(kind, List::All, &[]))
}

/// The items of the dated `kind`, sticky or not, visible at `moment`.
pub fn sticky_range(kind: ContentKind, sticky: bool, moment: Timestamp) -> Range {
    let list = if sticky {
        List::Sticky
    } else {
        List::NotSticky
    };
    seen(whole(list_prefix(kind, list, &[])), moment)
}

/// Every item of the dated `kind` by its own date.
pub fn date_range(kind: ContentKind) -> Range {
    whole(list_prefix(kind, List::Date, &[]))
}

/// The items of `kind` below `parent`, or at the top.
pub fn children_range(kind: ContentKind, parent: Option<&ContentPath>) -> Range {
    whole(list_prefix(kind, List::Slug, &[&parent_part(parent)]))
}

/// The item of `kind` with `slug` below `parent`, or at the top.
pub fn slug_range(kind: ContentKind, parent: Option<&ContentPath>, slug: &Slug) -> Range {
    let slug = [slug.as_str().as_bytes(), &[0]].concat();
    whole(list_prefix(
        kind,
        List::Slug,
        &[&parent_part(parent), &slug],
    ))
}

/// `author`'s items of the dated `kind` visible at `moment`.
pub fn author_range(kind: ContentKind, author: &IdentityName, moment: Timestamp) -> Range {
    let parts = [author.as_str().as_bytes(), &[0]];
    seen(whole(list_prefix(kind, List::Author, &parts)), moment)
}

/// The items of `kind` that have the term `id` or one below it.
pub fn term_range(kind: ContentKind, id: &TermId) -> Range {
    let parts = [term_key(id).as_bytes(), &[0][..]].concat();
    whole(list_prefix(kind, List::Term, &[&parts]))
}

/// The items of `kind` by its queryable field numbered `number`, those without a value last.
pub fn sorted_range(kind: ContentKind, number: u8, direction: Direction) -> Range {
    whole(list_prefix(
        kind,
        List::Value,
        &[&value_part(number, direction)],
    ))
}

/// The items of `kind` that have `value` in its queryable field numbered `number`.
pub fn value_range(kind: ContentKind, number: u8, value: &FieldValue) -> Range {
    let part = value_part(number, Direction::Ascending);
    whole(list_prefix(
        kind,
        List::Value,
        &[&part, &[0], &sort_bytes(value)],
    ))
}

/// The part of `range`, a whole list in a dated kind's order, that is visible at `moment`: the list
/// begins with the items of the latest instants.
pub fn seen((start, end): Range, moment: Timestamp) -> Range {
    ([&start[..], &descending(moment)].concat(), end)
}

/// The items of the dated `kind` visible at `moment` that became visible at an instant in
/// `[from, until)`. An item visible always is at the first instant, which no range takes in.
pub fn between_range(
    kind: ContentKind,
    moment: Timestamp,
    from: Timestamp,
    until: Timestamp,
) -> Range {
    let (prefix, _) = all_range(kind);
    let at = |instant| [&prefix[..], &descending(instant)].concat();
    // A path never holds 0xFF, so this comes after every entry of the instant.
    let after = |instant| [&at(instant)[..], &[0xFF]].concat();
    let start = after(until).max(at(moment));
    let end = if from == Timestamp::MIN {
        at(from)
    } else {
        after(from)
    };
    (start, end)
}

/// The entry of the item `id` in the one list that is about every kind: from when visitors see it,
/// earliest first. No kind's folder starts with a NUL.
pub fn schedule_entry(instant: Timestamp, id: &ContentId) -> Vec<u8> {
    [&[0], &ascending(instant).to_be_bytes()[..], &item_key(id)].concat()
}

/// The items that become visible after `after`. An item's key starts with a letter.
pub fn schedule_after(after: Timestamp) -> Range {
    let start = [&[0], &ascending(after).to_be_bytes()[..], &[0xFF]].concat();
    (start, vec![1])
}

/// The instant of an entry that [`schedule_entry`] wrote.
pub fn scheduled_instant(entry: &[u8]) -> Result<Timestamp, IndexError> {
    let bytes = entry
        .get(1..)
        .and_then(<[u8]>::first_chunk::<16>)
        .copied()
        .unwrap_or_default();
    let nanoseconds = (u128::from_be_bytes(bytes) ^ (1 << 127)).cast_signed();
    Timestamp::from_nanosecond(nanoseconds).map_err(damaged)
}

/// The tag of an item of `kind` that has the term of key `term` or one below it.
pub fn term_tag(kind: ContentKind, term: &str) -> Vec<u8> {
    [&kind_prefix(kind)[..], &[Tag::Term as u8], term.as_bytes()].concat()
}

/// The first bytes of the tags of the queryable field numbered `number` of `kind`.
fn value_tag_prefix(kind: ContentKind, number: u8) -> Vec<u8> {
    [&kind_prefix(kind)[..], &[Tag::Value as u8, number]].concat()
}

/// The tags of an item of `kind` with `value` in its queryable field numbered `number`.
pub fn value_tags(kind: ContentKind, number: u8, value: &FieldValue) -> Vec<Vec<u8>> {
    let prefix = value_tag_prefix(kind, number);
    let tag = |value| [&prefix[..], &sort_bytes(value)].concat();
    match value {
        FieldValue::List(values) => values.iter().map(tag).collect(),
        value => vec![tag(value)],
    }
}

/// The tags of the items of `kind` that meet `test` in its queryable field numbered `number`. The
/// first byte of a value is its type, and a value of another type than an end of a range is not in it.
pub fn test_range(kind: ContentKind, number: u8, test: &Test) -> Range {
    let ends = match test {
        Test::Equals(value) | Test::Contains(value) => [Some(value), Some(value)],
        Test::Between { from, to } => [from.as_ref(), to.as_ref()],
    };
    let [from, to] = ends.map(|end| end.map(sort_bytes));
    let type_of = |bytes: &Vec<u8>| bytes.first().copied().unwrap_or_default();
    let of_type = to.as_ref().map(|to| vec![type_of(to)]);
    let next_type = from.as_ref().map(|from| vec![type_of(from) + 1]);
    let start = from.into_iter().chain(of_type).max().unwrap_or_default();
    let end = to.into_iter().chain(next_type).min().unwrap_or(vec![0xFF]);
    let prefix = value_tag_prefix(kind, number);
    let key = |value: Vec<u8>| [&prefix[..], &value].concat();
    (key(start), key(end))
}

/// The address of `indexed`, none before all others, then its key. No key of an address and no folder
/// holds a NUL.
pub fn address_entry(indexed: &IndexedItem) -> Vec<u8> {
    let address = indexed.address.as_ref().map(Address::key);
    let address = address.as_ref().map_or("", AddressKey::as_str);
    [address.as_bytes(), &[0], &item_key(&indexed.item.id())].concat()
}

/// The folder of the kind and the path of the item of `entry`, which [`address_entry`] wrote.
pub fn addressed_item(entry: &[u8]) -> Option<(&str, &str)> {
    let entry = std::str::from_utf8(entry).ok();
    let item = entry.and_then(|entry| entry.split_once('\0'));
    item.and_then(|(_, item)| item.split_once('\0'))
}

/// The entry of `word` with a `stem` that it has only as it is written. No word holds a NUL.
pub fn written_as(word: &Word, stem: &Stem) -> Vec<u8> {
    [word.as_str().as_bytes(), &[0], stem.as_str().as_bytes()].concat()
}

/// The entries of [`written_as`] of `word`.
pub fn written_range(word: &Word) -> Range {
    let key = |end: u8| [word.as_str().as_bytes(), &[end]].concat();
    (key(0), key(1))
}

/// The words that begin with `beginning`. No text holds 0xFF.
pub fn beginning_range(beginning: &Word) -> Range {
    whole(beginning.as_str().as_bytes().to_vec())
}
