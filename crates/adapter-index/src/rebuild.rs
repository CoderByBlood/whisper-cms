//! A rebuild: one commit that replaces every record (specs/030-site-search research R15).

use std::collections::{BTreeSet, HashSet};
use std::fmt::Display;
use std::fs::File;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use application::index::{
    IndexBuild, IndexError, IndexRebuild, IndexedItem, IndexedTerm, StoredContent, encode_build,
    encode_content, encode_item, encode_redirect, encode_target, encode_term,
};
use domain::address::{Address, Target};
use domain::content::PatternName;
use domain::content::{ContentId, ContentTypes, VisibleFrom};
use domain::redirect::StoredRedirect;
use domain::search::{ItemWords, Place};
use tantivy::indexer::IndexWriterOptions;
use tantivy::merge_policy::NoMergePolicy;
use tantivy::schema::{Field, Term};
use tantivy::{Index, IndexWriter, SegmentReader, TantivyDocument, TantivyError};

use crate::given::{self, GIVEN, GivenWords};
use crate::layout::{
    LONGEST_KEY, Layout, Record, address_entry, ascending, item_key, plain_entries, record_key,
    schedule_entry, sitemap_range, stored_record, term_key, term_tag, value_tags, visible_entries,
    visible_instant, written_as,
};
use crate::lists::{Lists, has_content};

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

/// A rebuild of a [`crate::SiteIndex`]. Dropping it without committing leaves the index as it was.
/// While it lives, no other rebuild of the index starts, in this process or another.
pub struct SiteRebuild {
    writer: IndexWriter,
    layout: Layout,
    types: ContentTypes,
    folder: PathBuf,
    /// The keys put, so that a later record replaces an earlier one.
    keys: HashSet<Vec<u8>>,
    /// After how many records a segment ends, for an index that is left in several.
    each: Option<NonZeroUsize>,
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

/// The lookups of `indexed`, whose kind is declared in `types`.
fn lookups(indexed: &IndexedItem, types: &ContentTypes) -> Lookups {
    let entries = plain_entries(indexed);
    if indexed.visible_from == VisibleFrom::Never {
        return Lookups {
            entries,
            ..Lookups::default()
        };
    }
    let kind = indexed.item.kind();
    let own: Vec<String> = indexed.terms.iter().map(term_key).collect();
    let terms: BTreeSet<&str> = own
        .iter()
        .flat_map(|key| {
            std::iter::successors(Some(key.as_str()), |key| {
                key.rsplit_once('/').map(|(parent, _)| parent)
            })
        })
        .collect();
    let terms: Vec<&str> = terms.into_iter().collect();
    let (order, places) = visible_entries(indexed, &terms);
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
            .map(|term| term_tag(kind, term))
            .chain(tags)
            .collect(),
        order: Some(order),
    }
}

impl SiteRebuild {
    /// Starts to replace every record of `index`, whose folder is `folder`, and holds `lock`.
    pub(crate) fn new(
        index: &Index,
        lock: File,
        folder: PathBuf,
        types: ContentTypes,
        each: Option<NonZeroUsize>,
    ) -> Result<Self, IndexError> {
        index.tokenizers().register(GIVEN, GivenWords);
        writer(index, MEMORY)
            .and_then(|writer| {
                // Its own merges would run beside ours, and take segments away from it.
                writer.set_merge_policy(Box::new(NoMergePolicy));
                writer.delete_all_documents().map(|_| writer)
            })
            .map_err(unwritable(&folder))
            .map(|writer| Self {
                writer,
                layout: Layout::new().1,
                types,
                folder,
                keys: HashSet::new(),
                each,
                _lock: lock,
            })
    }

    /// Takes over the records of `sitemap`, as a segment of their own.
    pub(crate) fn keep(mut self, sitemap: &Lists) -> Result<Self, IndexError> {
        let copied = sitemap.keys(&sitemap_range()).and_then(|keys| {
            keys.iter().try_for_each(|key| {
                sitemap.record(key).and_then(|record| {
                    let mut document = TantivyDocument::default();
                    document.add_bytes(self.layout.key, key);
                    let record = record.as_deref().unwrap_or_default();
                    document.add_bytes(self.layout.record, &stored_record(record));
                    let added = self.writer.add_document(document);
                    added.map(drop).map_err(unwritable(&self.folder))
                })
            })
        });
        copied
            .and_then(|()| {
                // What is prepared stays, and is committed with all that follows.
                let prepared = self.writer.prepare_commit().map(drop);
                prepared.map_err(unwritable(&self.folder))
            })
            .map(|()| self)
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
        if self.keys.contains(&key) {
            self.writer
                .delete_term(Term::from_field_bytes(self.layout.key, &key));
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

    /// Writes a record without lookups.
    fn write_plain(&mut self, record: Record, key: &[u8], value: &[u8]) -> Result<(), IndexError> {
        self.write(record_key(record, key), value, &Lookups::default(), None)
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
        let lookups = lookups(item, &self.types);
        let words = words.filter(|_| item.visible_from != VisibleFrom::Never);
        let words = words.map(|words| (item, words));
        self.write(key, &encode_item(item), &lookups, words)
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

    fn commit(mut self, build: &IndexBuild) -> Result<(), IndexError> {
        let failed = unwritable(&self.folder);
        self.write_plain(Record::Build, &[], &encode_build(build))
            .and_then(|()| self.writer.commit().map(drop).map_err(failed))
            .map(|()| {
                // The new index is whole from here on, so what follows only makes it quicker and
                // smaller: a failure leaves several segments or old files, which the next rebuild
                // replaces.
                if self.each.is_none() {
                    merge(&mut self.writer, self.layout.key);
                }
                drop(self.writer.wait_merging_threads());
            })
    }
}

/// Makes one segment of all content, without deleted records, and removes the files that are not used.
/// A sitemap stays in its own. A file that a reader holds open on Windows is removed by a later rebuild.
fn merge(writer: &mut IndexWriter, key: Field) {
    let merged = writer
        .index()
        .searchable_segments()
        .and_then(|segments| {
            let mut content = Vec::new();
            let read = segments.iter().try_for_each(|segment| {
                SegmentReader::open(segment)
                    .and_then(|reader| has_content(&reader, key))
                    .map(|found| content.extend(found.then(|| segment.meta().clone())))
            });
            read.map(|()| content)
        })
        .and_then(|segments| {
            if segments.len() > 1 || segments.iter().any(tantivy::SegmentMeta::has_deletes) {
                let ids: Vec<_> = segments.iter().map(tantivy::SegmentMeta::id).collect();
                writer.merge(&ids).wait().map(drop)
            } else {
                Ok(())
            }
        });
    drop(merged.and_then(|()| writer.garbage_collect_files().wait()));
}
