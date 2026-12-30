//! A rebuild: one commit that replaces every record (specs/030-site-search research R15).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Display;
use std::fs::File;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use application::index::{
    Asked, FormerAddress, IndexBuild, IndexError, IndexRebuild, IndexUpdate, IndexedItem,
    IndexedTerm, RecordName, RecordState, StoredContent, encode_build, encode_content,
    encode_former, encode_item, encode_redirect, encode_state, encode_target, encode_term,
};
use domain::address::{Address, Target};
use domain::content::PatternName;
use domain::content::{ContentId, ContentKind, ContentTypes, TermId, VisibleFrom};
use domain::redirect::StoredRedirect;
use domain::search::{ItemWords, Place};
use tantivy::indexer::IndexWriterOptions;
use tantivy::merge_policy::NoMergePolicy;
use tantivy::schema::{Field, Term};
use tantivy::{Index, IndexWriter, SegmentMeta, TantivyDocument, TantivyError};

use crate::given::{self, GIVEN, GivenWords};
use crate::layout::{
    LONGEST_KEY, Layout, Record, TermKeys, address_entry, ascending, asked_entry, item_key,
    named_keys, plain_entries, record_key, schedule_entry, state_key, stored_record, term_key,
    value_tags, visible_entries, visible_instant, written_as,
};

/// The memory in which a rebuild collects records and keys before it writes them.
const MEMORY: usize = 32 * 1024 * 1024;

/// Who writes into `index`, collecting up to `memory` bytes, with as few threads as there can be: `tantivy` merges
/// nothing by itself here, and each thread keeps memory of its own.
pub fn writer(index: &Index, memory: usize) -> Result<IndexWriter, TantivyError> {
    let options = IndexWriterOptions::builder()
        .memory_budget_per_thread(memory)
        .num_worker_threads(1)
        .num_merge_threads(1);
    index.writer_with_options(options.build())
}

/// How many bytes of small records wait to be written next to each other. Bodies between them would have to be unpacked
/// too by who reads all of them, as an update and a sitemap do.
const TOGETHER: usize = 1024 * 1024;

/// What an item adds to its record: nothing for any other record.
#[derive(Default)]
struct Lookups {
    entries: Vec<Vec<u8>>,
    tags: Vec<Vec<u8>>,
    /// Its place among the items of its kind, if visitors see it at some moment.
    order: Option<Vec<u8>>,
}

/// Adds to `document` what a search needs of `indexed` with its `words`. An item that visitors never
/// see has nothing.
fn add_words(
    document: &mut TantivyDocument,
    layout: &Layout,
    indexed: &IndexedItem,
    words: &ItemWords,
) {
    let instant = |instant| ascending(instant).to_be_bytes();
    let since = visible_instant(indexed.visible_from);
    document.add_bytes(layout.since, &instant(since));
    if let Some(date) = indexed.item.details().dates.date() {
        document.add_bytes(layout.date, &instant(date.instant()));
    }
    document.add_bytes(layout.address, &address_entry(indexed));
    document.add_u64(layout.length, words.length());
    let mut written: BTreeSet<Vec<u8>> = BTreeSet::new();
    let places = Place::ALL.into_iter().zip(layout.words).zip(layout.stems);
    for ((place, field), stemmed) in places {
        let spots = words.spots(place);
        let of_words = spots
            .iter()
            .map(|spot| (spot.position(), spot.form().word().as_str()));
        document.add_text(field, given::written(of_words));
        let of_stems = spots.iter().flat_map(|spot| {
            let stems = spot.form().stems().iter();
            stems.map(|stem| (spot.position(), stem.as_str()))
        });
        document.add_text(stemmed, given::written(of_stems));
        written.extend(spots.iter().filter_map(|spot| {
            let stem = spot.form().accented_stem();
            stem.map(|stem| written_as(spot.form().word(), stem))
        }));
    }
    for entry in &written {
        document.add_bytes(layout.written, entry);
    }
}

/// A rebuild of a [`crate::SiteIndex`], or an update of single records. Dropping it without committing leaves the index as it was.
/// While it lives, no other one of the index starts, in this process or another.
pub struct SiteRebuild {
    writer: IndexWriter,
    layout: Layout,
    types: ContentTypes,
    /// What the items of each kind have for each of their terms.
    terms: BTreeMap<ContentKind, HashMap<TermId, Vec<TermKeys>>>,
    folder: PathBuf,
    /// The small records, with their keys, that are to be written together.
    waiting: Vec<(Vec<u8>, Vec<u8>)>,
    /// How many bytes those have.
    waits: usize,
    /// The keys put, so that a later record replaces an earlier one.
    keys: HashSet<Vec<u8>>,
    /// After how many records a segment ends, for an index that is left in several.
    each: Option<NonZeroUsize>,
    /// Whether the records that are there stay, but for those that are put or removed.
    update: bool,
    /// Held until the writer is gone.
    _lock: File,
}

impl std::fmt::Debug for SiteRebuild {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteRebuild")
            .finish_non_exhaustive()
    }
}

/// The lookups of `indexed`, whose kind is declared in `types`. What its kind has for the terms so far is `known`.
fn lookups(
    indexed: &IndexedItem,
    types: &ContentTypes,
    known: &mut HashMap<TermId, Vec<TermKeys>>,
) -> Lookups {
    let entries = plain_entries(indexed);
    if indexed.visible_from == VisibleFrom::Never {
        return Lookups {
            entries,
            ..Lookups::default()
        };
    }
    let kind = indexed.item.kind();
    for id in &indexed.terms {
        if !known.contains_key(id) {
            known.insert(id.clone(), TermKeys::of(kind, id));
        }
    }
    let own = indexed.terms.iter().filter_map(|id| known.get(id));
    let terms: BTreeSet<&TermKeys> = own.flatten().collect();
    let (order, places) = visible_entries(indexed, terms.iter().copied());
    // Each value of the item, with the defaults of its kind.
    let declared = types.get(kind);
    let values = declared.map(|declared| declared.complete(&indexed.item.details().fields));
    let queryable = declared.iter().flat_map(|declared| declared.queryable());
    let tags = queryable.flat_map(|(number, field)| {
        let value = values.as_ref().and_then(|values| values.get(field.name()));
        value_tags(kind, number, value)
    });
    let scheduled = indexed
        .visible_from
        .instant()
        .map(|instant| schedule_entry(instant, &indexed.item.id()));
    Lookups {
        entries: entries
            .into_iter()
            .chain(places)
            .chain(scheduled)
            .chain([order.clone()])
            .collect(),
        tags: terms
            .iter()
            .map(|term| term.tag.clone())
            .chain(tags)
            .collect(),
        order: Some(order),
    }
}

impl SiteRebuild {
    /// Starts to replace every record of `index`, or with `update` single ones. Its folder is `folder`, and it holds
    /// `lock`.
    pub(crate) fn new(
        (index, lock): (&Index, File),
        folder: PathBuf,
        types: ContentTypes,
        each: Option<NonZeroUsize>,
        update: bool,
    ) -> Result<Self, IndexError> {
        index.tokenizers().register(GIVEN, GivenWords);
        writer(index, MEMORY)
            .and_then(|writer| {
                // Its own merges would run beside ours, and take segments away from it.
                writer.set_merge_policy(Box::new(NoMergePolicy));
                if update {
                    // One that was killed may have left a file with a name that this one needs.
                    drop(writer.garbage_collect_files().wait());
                    Ok(writer)
                } else {
                    writer.delete_all_documents().map(|_| writer)
                }
            })
            .map_err(unwritable(&folder))
            .map(|writer| Self {
                writer,
                layout: Layout::new().1,
                types,
                terms: BTreeMap::new(),
                folder,
                waiting: Vec::new(),
                waits: 0,
                keys: HashSet::new(),
                each,
                update,
                _lock: lock,
            })
    }

    /// Writes `record` with its `key` and `lookups`, instead of an earlier record with this key.
    fn write(
        &mut self,
        key: Vec<u8>,
        record: &[u8],
        lookups: &Lookups,
        words: Option<(&IndexedItem, &ItemWords)>,
    ) -> Result<(), IndexError> {
        let all = lookups.entries.iter().chain(&lookups.tags).chain([&key]);
        let longest = all.map(Vec::len).max().unwrap_or_default();
        if longest > LONGEST_KEY {
            let reason = format!("a key of {longest} bytes is over the limit of {LONGEST_KEY}");
            return Err(unwritable(&self.folder)(reason));
        }
        let mut document = TantivyDocument::default();
        document.add_bytes(self.layout.key, &key);
        document.add_bytes(self.layout.record, &stored_record(record));
        let mut add = |field: Field, values: &[Vec<u8>]| {
            for value in values {
                document.add_bytes(field, value);
            }
        };
        add(self.layout.list, &lookups.entries);
        add(self.layout.tag, &lookups.tags);
        add(self.layout.order, lookups.order.as_slice());
        if let Some((indexed, words)) = words {
            add_words(&mut document, &self.layout, indexed, words);
        }
        if self.update || self.keys.contains(&key) {
            self.delete(&key);
        }
        self.keys.insert(key);
        let segment_ends = self
            .each
            .is_some_and(|each| self.keys.len().is_multiple_of(each.get()));
        self.writer
            .add_document(document)
            .and_then(|_| {
                if segment_ends {
                    // What is prepared stays, and is committed with all that follows.
                    self.writer.prepare_commit().map(drop)
                } else {
                    Ok(())
                }
            })
            .map_err(unwritable(&self.folder))
    }

    /// Deletes the record that has this `key` until now.
    fn delete(&self, key: &[u8]) {
        self.writer
            .delete_term(Term::from_field_bytes(self.layout.key, key));
    }

    /// Writes a record without lookups.
    fn write_plain(&mut self, record: Record, key: &[u8], value: &[u8]) -> Result<(), IndexError> {
        self.write(record_key(record, key), value, &Lookups::default(), None)
    }

    /// Writes the small `record` with its `key` together with others of its sort.
    fn write_together(&mut self, key: Vec<u8>, record: Vec<u8>) -> Result<(), IndexError> {
        self.waits += key.len() + record.len();
        self.waiting.push((key, record));
        if self.waits < TOGETHER {
            return Ok(());
        }
        self.write_waiting()
    }

    /// Writes the records that wait, in the order in which they came.
    fn write_waiting(&mut self) -> Result<(), IndexError> {
        self.waits = 0;
        let mut waiting = std::mem::take(&mut self.waiting).into_iter();
        waiting.try_for_each(|(key, record)| self.write(key, &record, &Lookups::default(), None))
    }
}

/// An index that cannot be created or written in `folder`.
pub fn unwritable<E: Display>(folder: &std::path::Path) -> impl Fn(E) -> IndexError + use<E> {
    let path = folder.to_path_buf();
    move |error| IndexError::Unwritable {
        path: path.clone(),
        reason: error.to_string(),
    }
}

impl IndexRebuild for SiteRebuild {
    fn put(&mut self, item: &IndexedItem, words: Option<&ItemWords>) -> Result<(), IndexError> {
        let key = record_key(Record::Item, &item_key(&item.item.id()));
        let terms = self.terms.entry(item.item.kind()).or_default();
        let lookups = lookups(item, &self.types, terms);
        let words = words.filter(|_| item.visible_from != VisibleFrom::Never);
        let words = words.map(|words| (item, words));
        let facts = IndexedItem {
            body: String::new(),
            ..item.clone()
        };
        let of = record_key(Record::Facts, &item_key(&item.item.id()));
        self.write(key, &encode_item(item), &lookups, words)
            .and_then(|()| self.write_together(of, encode_item(&facts)))
    }

    fn put_content(&mut self, id: &ContentId, content: &StoredContent) -> Result<(), IndexError> {
        self.write_plain(Record::Content, &item_key(id), &encode_content(content))
    }

    fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError> {
        self.write_plain(Record::Pattern, name.as_str().as_bytes(), body.as_bytes())
    }

    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        let key = term_key(term.term.id());
        self.write_plain(Record::Term, key.as_bytes(), &encode_term(term))
    }

    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError> {
        let key = address.key();
        self.write_plain(
            Record::Address,
            key.as_str().as_bytes(),
            &encode_target(target),
        )
    }

    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        let key = redirect.address().key();
        self.write_plain(
            Record::Redirect,
            key.as_str().as_bytes(),
            &encode_redirect(redirect),
        )
    }

    fn put_state(&mut self, name: &RecordName, state: &RecordState) -> Result<(), IndexError> {
        self.write_together(state_key(name), encode_state(name, state))
    }

    fn put_asked(&mut self, id: &ContentId, asked: &BTreeSet<Asked>) -> Result<(), IndexError> {
        let lookups = Lookups {
            entries: { asked.iter() }
                .map(|asked| asked_entry(asked, id))
                .collect(),
            ..Lookups::default()
        };
        let key = record_key(Record::Asked, &item_key(id));
        self.write(key, &[], &lookups, None)
    }

    fn put_former(&mut self, target: &Target, former: &[FormerAddress]) -> Result<(), IndexError> {
        self.write_plain(
            Record::Former,
            &encode_target(target),
            &encode_former(target, former),
        )
    }

    fn commit(mut self, build: &IndexBuild) -> Result<(), IndexError> {
        let failed = unwritable(&self.folder);
        self.write_waiting()
            .and_then(|()| self.write_plain(Record::Build, &[], &encode_build(build)))
            .and_then(|()| self.writer.commit().map(drop).map_err(failed))
            .map(|()| {
                // The new index is whole from here on, so what follows only makes it quicker and
                // smaller: a failure leaves several segments or old files, which the next rebuild
                // replaces.
                if self.each.is_none() && !self.update {
                    merge(&mut self.writer);
                }
                drop(self.writer.wait_merging_threads());
            })
    }
}

impl IndexUpdate for SiteRebuild {
    fn remove(&mut self, name: &RecordName) -> Result<(), IndexError> {
        // One that waits would be written after it was removed.
        self.write_waiting().map(|()| {
            let keys = named_keys(name).into_iter().chain([state_key(name)]);
            keys.for_each(|key| self.delete(&key));
        })
    }
}

/// Puts together what updates left in the folder of `index`, which nobody else writes into.
pub fn tidy(index: &Index) -> Result<(), TantivyError> {
    writer(index, MEMORY).map(|mut writer| {
        writer.set_merge_policy(Box::new(NoMergePolicy));
        merge(&mut writer);
        drop(writer.wait_merging_threads());
    })
}

/// Makes one segment of all records, without deleted ones, and removes the files that are not used. A file
/// that a reader holds open on Windows is removed by a later rebuild.
fn merge(writer: &mut IndexWriter) {
    let merged = writer
        .index()
        .searchable_segment_metas()
        .and_then(|segments| {
            if segments.len() > 1 || segments.iter().any(SegmentMeta::has_deletes) {
                let ids: Vec<_> = segments.iter().map(SegmentMeta::id).collect();
                writer.merge(&ids).wait().map(drop)
            } else {
                Ok(())
            }
        });
    drop(merged.and_then(|()| writer.garbage_collect_files().wait()));
}
