//! The fields of the index and their keys (specs/030-site-search data-model.md, *Fields of the
//! index*). Every list is a run of sorted keys, so a page of it is one range. An entry of a list
//! ends with the path of its item and from when visitors see it, so that nothing else is read for it.

use std::fmt::Display;

use application::index::{
    Asked, IndexError, IndexedItem, RecordName, Test, encode_target, sort_bytes,
};
use domain::address::{Address, AddressKey};
use domain::configuration::Fingerprint;
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentTypes, FieldValue, Slug, TaxonomySlug,
    TermId, VisibleFrom,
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
    /// An item without its body, by [`item_key`].
    Facts = b'e',
    /// The final HTML of an item, by [`item_key`].
    Content = b'h',
    /// A term, by [`term_key`]: a taxonomy's terms are in path order.
    Term = b't',
    /// What an address names, by its `AddressKey`.
    Address = b'a',
    /// The redirects from an address, by its `AddressKey`.
    Redirect = b'r',
    /// The body of a pattern, by its name.
    Pattern = b'p',
    /// What the text of an item asked for, by [`item_key`]: only its entries say it.
    Asked = b'k',
    /// The state of a record, by the key of that.
    State = b's',
    /// The former addresses of an item, a term, or a listing, by what `encode_target` makes of it.
    Former = b'f',
    /// A file of the sitemap, by its name. This and [`Self::Made`] are in an index of their own.
    Sitemap = b'x',
    /// What the sitemap was made from, of which there is one.
    Made = b'y',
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

/// The keys of what is stored for `name`: its record first, and for an item also what is known of it without its body,
/// its final HTML, and what it asked for.
pub fn named_keys(name: &RecordName) -> Vec<Vec<u8>> {
    match name {
        RecordName::Item(id) => [Record::Item, Record::Facts, Record::Content, Record::Asked]
            .map(|record| record_key(record, &item_key(id)))
            .to_vec(),
        RecordName::Pattern(name) => vec![record_key(Record::Pattern, name.as_str().as_bytes())],
        RecordName::Term(id) => vec![record_key(Record::Term, term_key(id).as_bytes())],
        RecordName::Address(key) => vec![record_key(Record::Address, key.as_str().as_bytes())],
        RecordName::Redirect(key) => vec![record_key(Record::Redirect, key.as_str().as_bytes())],
        RecordName::Former(target) => vec![record_key(Record::Former, &encode_target(target))],
    }
}

/// The key of the state of the record `name`.
pub fn state_key(name: &RecordName) -> Vec<u8> {
    let of = named_keys(name).into_iter().next().unwrap_or_default();
    record_key(Record::State, &of)
}

/// The keys of every record of the sort `record`: no key goes on with 0xFF.
pub fn every(record: Record) -> Range {
    (record_key(record, &[]), record_key(record, &[0xFF]))
}

/// The first bytes of the entries of the items that asked for `asked`. It is there as its digest, so that no entry
/// is long and none starts as that of another thing does. No kind's folder and no entry of the schedule starts so.
fn asked_prefix(asked: &Asked) -> Vec<u8> {
    let (sort, name) = match asked {
        Asked::Item(id) => (b'i', item_key(id)),
        Asked::Pattern(name) => (b'p', name.as_str().as_bytes().to_vec()),
        Asked::Medium(path) => (b'm', path.as_str().as_bytes().to_vec()),
    };
    let digest = Fingerprint::of(&[&[sort], &name[..]].concat());
    [&[2], &digest.as_bytes()[..]].concat()
}

/// The entry that says that the item `id` asked for `asked`.
pub fn asked_entry(asked: &Asked, id: &ContentId) -> Vec<u8> {
    [asked_prefix(asked), item_key(id)].concat()
}

/// The entries of the items that asked for `asked`.
pub fn asked_range(asked: &Asked) -> Range {
    whole(asked_prefix(asked))
}

/// The item of an entry that [`asked_entry`] wrote for `asked`, of a kind of `types`.
pub fn asking_item(
    entry: &[u8],
    asked: &Asked,
    types: &ContentTypes,
) -> Result<ContentId, IndexError> {
    { entry.strip_prefix(&asked_prefix(asked)[..]) }
        .and_then(|key| std::str::from_utf8(key).ok())
        .and_then(|key| key.split_once('\0'))
        .and_then(|(folder, path)| types.kind_of(folder).zip(ContentPath::new(path).ok()))
        .map(|(kind, path)| ContentId::new(kind, path))
        .ok_or_else(|| damaged("an entry of an item that is none"))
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

/// The last byte of an entry that says from when visitors see its item: after its path, or, once, right before it.
const FROM_AFTER: u8 = 0;
const FROM_BEFORE: u8 = 1;

/// The path of `indexed`, a NUL, so that a shorter path comes first, the bytes `from`, the length of the path, and
/// the byte `last`. A path that is too long for its length has a key that is over [`LONGEST_KEY`].
fn ended(indexed: &IndexedItem, from: &[u8], last: u8) -> Vec<u8> {
    let path = indexed.item.path().as_str().as_bytes();
    let length = u16::try_from(path.len()).unwrap_or(u16::MAX).to_be_bytes();
    [path, &[0], from, &length, &[last]].concat()
}

/// The end of an entry of `indexed` in a list whose order does not say from when visitors see it: with that
/// ([`ascending`]).
fn entry_end(indexed: &IndexedItem) -> Vec<u8> {
    // One that visitors never see is after every moment, and only lists of all items have it.
    let from = if indexed.visible_from == VisibleFrom::Never {
        u128::MAX
    } else {
        ascending(visible_instant(indexed.visible_from))
    };
    ended(indexed, &from.to_be_bytes(), FROM_AFTER)
}

/// The path of the item of `entry`, and from when visitors see it. Every entry was written with
/// [`entry_end`] or [`place`], so there are both.
pub fn entry_parts(entry: &[u8]) -> (&[u8], u128) {
    let (rest, [high, low, last]) = entry.split_last_chunk().unwrap_or((&[], &[0; 3]));
    let after = rest.split_last_chunk().filter(|_| *last == FROM_AFTER);
    let end = after.map_or(rest, |(rest, _)| rest);
    let end = end.len().saturating_sub(1);
    let start = end.saturating_sub(usize::from(u16::from_be_bytes([*high, *low])));
    let (before, path) = rest.get(..end).unwrap_or_default().split_at(start);
    let from = match after {
        Some((_, from)) => u128::from_be_bytes(*from),
        // Such a list has the latest first ([`descending`]).
        None => before
            .last_chunk()
            .map_or(0, |from| !u128::from_be_bytes(*from)),
    };
    (path, from)
}

/// The place of `indexed` in its kind's order: for a dated kind the instant it becomes visible, newest first, which
/// is there once, as many lists have these entries, then its path; for a hierarchical kind its path, with
/// [`entry_end`].
fn place(indexed: &IndexedItem) -> Vec<u8> {
    match indexed.item {
        ContentItem::Post(_) => {
            let instant = descending(visible_instant(indexed.visible_from));
            [&instant[..], &ended(indexed, &[], FROM_BEFORE)].concat()
        }
        ContentItem::Page(_) => entry_end(indexed),
    }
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

/// What each item of a kind has for one of its terms or one above it, made once for all of them.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TermKeys {
    /// The first bytes of its entry in the list of the term.
    list: Vec<u8>,
    /// Its tag.
    pub tag: Vec<u8>,
}

impl TermKeys {
    /// Those of the items of `kind` for the term `id` and for each above it.
    pub fn of(kind: ContentKind, id: &TermId) -> Vec<Self> {
        let key = term_key(id);
        let keys = std::iter::successors(Some(key.as_str()), |key| {
            key.rsplit_once('/').map(|(parent, _)| parent)
        });
        keys.map(|key| Self {
            list: term_prefix(kind, key),
            tag: term_tag(kind, key),
        })
        .collect()
    }
}

/// The first bytes of the entries of the items of `kind` that have the term of key `term` or one below it.
fn term_prefix(kind: ContentKind, term: &str) -> Vec<u8> {
    list_prefix(kind, List::Term, &[term.as_bytes(), &[0]])
}

/// The entry of `indexed`, an item visible at some moment, among all of its kind, and its other
/// entries in its kind's order: sticky or not and by its author for a dated kind, and for each of
/// its `terms` and those above them.
pub fn visible_entries<'a>(
    indexed: &IndexedItem,
    terms: impl IntoIterator<Item = &'a TermKeys>,
) -> (Vec<u8>, Vec<Vec<u8>>) {
    let kind = indexed.item.kind();
    let place = place(indexed);
    let entry = |list, part: &[u8]| list_prefix(kind, list, &[part, &place]);
    let of_terms = terms
        .into_iter()
        .map(|term| [&term.list[..], &place].concat());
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
    whole(term_prefix(kind, &term_key(id)))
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

/// What the tag of an item without a value has in its place: more than any value or end of a range,
/// so no test finds it.
const NO_VALUE: [u8; 2] = [0xFF, 0];

/// The tags of an item of `kind` with `value` in its queryable field numbered `number`.
pub fn value_tags(kind: ContentKind, number: u8, value: Option<&FieldValue>) -> Vec<Vec<u8>> {
    let prefix = value_tag_prefix(kind, number);
    let tag = |value: &[u8]| [&prefix[..], value].concat();
    match value {
        Some(FieldValue::List(values)) => {
            values.iter().map(|value| tag(&sort_bytes(value))).collect()
        }
        Some(value) => vec![tag(&sort_bytes(value))],
        None => vec![tag(&NO_VALUE)],
    }
}

/// The tags of the values of the queryable field numbered `number` of `kind`, whose order is that of
/// the values, and the one of the items without a value.
pub fn sorted_tags(kind: ContentKind, number: u8) -> [Range; 2] {
    let prefix = value_tag_prefix(kind, number);
    let none = [&prefix[..], &NO_VALUE].concat();
    [whole(prefix), (none.clone(), none)]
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
