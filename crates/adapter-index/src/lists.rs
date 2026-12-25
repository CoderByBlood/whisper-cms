//! Reading the lists and records of an index, which has one segment after a rebuild. It has several
//! when a rebuild was stopped between its commit and its merge, so each is read by itself, and what
//! they give is put in order. No error here can be caused by a test: the checksums of every file are
//! checked before. So the steps are chained, which leaves no region that only a failure reaches.

use application::index::IndexError;
use tantivy::directory::OwnedBytes;
use tantivy::postings::{SegmentPostings, TermInfo};
use tantivy::schema::{Field, IndexRecordOption, Term};
use tantivy::store::StoreReader;
use tantivy::{
    DocId, DocSet, InvertedIndexReader, Searcher, SegmentReader, TERMINATED, TantivyError,
};

use crate::layout::{Layout, ORDER_NAME, Range, damaged, entry_parts, record_within};
use crate::search::Remembered;

/// How many blocks of records a reader keeps unpacked for each segment.
const KEPT_BLOCKS: usize = 16;

/// Which part of a list is wanted.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub skip: usize,
    pub take: usize,
}

impl Window {
    /// At most `limit` from position `offset`.
    pub fn new(offset: u64, limit: u64) -> Self {
        let size = |number| usize::try_from(number).unwrap_or(usize::MAX);
        Self {
            skip: size(offset),
            take: size(limit),
        }
    }
}

/// What a window has of the entries that it was offered in order.
struct Page {
    window: Window,
    entries: Vec<Vec<u8>>,
}

impl Page {
    const fn new(window: Window) -> Self {
        Self {
            window,
            entries: Vec::new(),
        }
    }

    const fn full(&self) -> bool {
        self.entries.len() >= self.window.take
    }

    fn offer(&mut self, entry: &[u8]) {
        match self.window.skip.checked_sub(1) {
            Some(left) => self.window.skip = left,
            None => self.entries.push(entry.to_vec()),
        }
    }
}

/// The documents of one segment that meet several conditions.
pub struct Among {
    /// For each document, how many of the conditions it met in turn.
    met: Vec<usize>,
    conditions: usize,
}

impl Among {
    pub fn holds(&self, document: DocId) -> bool {
        usize::try_from(document)
            .ok()
            .and_then(|document| self.met.get(document))
            == Some(&self.conditions)
    }
}

/// The documents of `postings` that are not deleted.
pub fn alive(
    mut postings: SegmentPostings,
    segment: &SegmentReader,
) -> impl Iterator<Item = DocId> {
    let first = Some(postings.doc());
    std::iter::successors(first, move |_| Some(postings.advance()))
        .take_while(|document| *document != TERMINATED)
        .filter(|document| !segment.is_deleted(*document))
}

/// The documents of `segment` that have the term of `info`.
fn documents(
    segment: &SegmentReader,
    index: &InvertedIndexReader,
    info: &TermInfo,
) -> Result<impl Iterator<Item = DocId>, IndexError> {
    index
        .read_postings_from_terminfo(info, IndexRecordOption::Basic)
        .map_err(damaged)
        .map(|postings| alive(postings, segment))
}

/// The first document of `segment` that has the term of `info`. For a segment without deleted ones,
/// as after a rebuild, this copies much less than [`documents`].
fn first(
    segment: &SegmentReader,
    index: &InvertedIndexReader,
    info: &TermInfo,
) -> Result<Option<DocId>, IndexError> {
    if segment.has_deletes() {
        return documents(segment, index, info).map(|mut documents| documents.next());
    }
    index
        .read_block_postings_from_terminfo(info, IndexRecordOption::Basic)
        .map_err(damaged)
        .map(|block| block.docs().first().copied())
}

/// Shows `visit` the keys of `field` in `range`, in order, until it answers `false` or fails.
pub fn scan(
    segment: &SegmentReader,
    field: Field,
    (start, end): &Range,
    mut visit: impl FnMut(&[u8], &TermInfo, &InvertedIndexReader) -> Result<bool, IndexError>,
) -> Result<(), IndexError> {
    segment
        .inverted_index(field)
        .map_err(damaged)
        .and_then(|index| {
            let range = index.terms().range().ge(start).le(end);
            range.into_stream().map_err(damaged).and_then(|mut keys| {
                let mut going = Ok(true);
                while going == Ok(true) && keys.advance() {
                    going = visit(keys.key(), keys.value(), &index);
                }
                going.map(drop)
            })
        })
}

/// One committed state of the index.
pub struct Lists {
    pub searcher: Searcher,
    pub layout: Layout,
    /// The records of each segment.
    stores: Vec<StoreReader>,
    /// What the last search saw of each segment.
    pub remembered: Vec<Remembered>,
}

impl Lists {
    /// What `searcher` has.
    pub fn new(searcher: Searcher) -> Result<Self, TantivyError> {
        let stores: Result<Vec<_>, _> = searcher
            .segment_readers()
            .iter()
            .map(|segment| segment.get_store_reader(KEPT_BLOCKS))
            .collect();
        stores.map_err(TantivyError::from).map(|stores| Self {
            remembered: stores.iter().map(|_| Remembered::default()).collect(),
            searcher,
            layout: Layout::new().1,
            stores,
        })
    }

    /// What `read` gives for each segment for its own part of `window`, put in order: a page of
    /// entries.
    fn page(
        &self,
        window: Window,
        mut read: impl FnMut(usize, &SegmentReader, &mut Page) -> Result<(), IndexError>,
    ) -> Result<Vec<Vec<u8>>, IndexError> {
        let segments = self.searcher.segment_readers();
        // The first entries of all are among the first of each. One segment skips by itself, which
        // copies nothing.
        let (each, whole) = if segments.len() == 1 {
            (window, Window { skip: 0, ..window })
        } else {
            let take = window.skip.saturating_add(window.take);
            (Window { skip: 0, take }, window)
        };
        let pages: Result<Vec<_>, _> = segments
            .iter()
            .enumerate()
            .map(|(at, segment)| {
                let mut page = Page::new(each);
                read(at, segment, &mut page).map(|()| page.entries)
            })
            .collect();
        pages.map(|pages| {
            let mut entries = pages.concat();
            entries.sort_unstable();
            entries
                .into_iter()
                .skip(whole.skip)
                .take(whole.take)
                .collect()
        })
    }

    /// The part `window` of the entries in `range` of items that visitors see at the instant `by` or
    /// earlier, as [`crate::layout::ascending`] writes it, and that have every one of `tags`.
    pub fn listed(
        &self,
        range: &Range,
        by: u128,
        tags: &[Range],
        window: Window,
    ) -> Result<Vec<Vec<u8>>, IndexError> {
        let among = self.among(tags);
        among.and_then(|among| {
            self.page(window, |at, segment, page| {
                let among = among.get(at).filter(|_| !tags.is_empty());
                scan(segment, self.layout.list, range, |entry, info, index| {
                    let seen = entry_parts(entry).1 <= by;
                    // Without conditions and deleted documents, there is nothing to look up.
                    let held = if seen && (among.is_some() || segment.has_deletes()) {
                        documents(segment, index, info).map(|mut documents| {
                            documents.any(|one| among.is_none_or(|among| among.holds(one)))
                        })
                    } else {
                        Ok(seen)
                    };
                    held.map(|held| {
                        let more = !page.full();
                        if more && held {
                            page.offer(entry);
                        }
                        more
                    })
                })
            })
        })
    }

    /// The part `window` of the items that visitors see at the instant `by` and that have every one
    /// of `tags`, in the order of their kind, by their entries in [`Layout::order`].
    pub fn matching(
        &self,
        by: u128,
        tags: &[Range],
        window: Window,
    ) -> Result<Vec<Vec<u8>>, IndexError> {
        let among = self.among(tags);
        among.and_then(|among| {
            self.page(window, |at, segment, page| {
                let column = segment.fast_fields().bytes(ORDER_NAME).map_err(damaged);
                // Without the column, the segment has no items.
                let column = column.map(|column| column.zip(among.get(at)));
                column.and_then(|both| {
                    both.map_or(Ok(()), |(column, among)| {
                        // The rank of an entry in the column is its place among the entries.
                        let mut ranks: Vec<u64> = segment
                            .doc_ids_alive()
                            .filter(|document| among.holds(*document))
                            .filter_map(|document| column.term_ords(document).next())
                            .collect();
                        ranks.sort_unstable();
                        let mut entry = Vec::new();
                        ranks.into_iter().try_for_each(|rank| {
                            if page.full() {
                                return Ok(());
                            }
                            entry.clear();
                            column
                                .ord_to_bytes(rank, &mut entry)
                                .map_err(damaged)
                                .map(|_| {
                                    if entry_parts(&entry).1 <= by {
                                        page.offer(&entry);
                                    }
                                })
                        })
                    })
                })
            })
        })
    }

    /// For each segment, the documents that have a tag in each of `tags`.
    fn among(&self, tags: &[Range]) -> Result<Vec<Among>, IndexError> {
        self.within(self.layout.tag, tags)
    }

    /// For each segment, the documents that have a key of `field` in each of `ranges`.
    pub fn within(&self, field: Field, ranges: &[Range]) -> Result<Vec<Among>, IndexError> {
        self.searcher
            .segment_readers()
            .iter()
            .map(|segment| {
                let documents_of = usize::try_from(segment.max_doc()).unwrap_or(usize::MAX);
                let mut met = vec![0; if ranges.is_empty() { 0 } else { documents_of }];
                let found = ranges.iter().enumerate().try_for_each(|(turn, range)| {
                    scan(segment, field, range, |_, info, index| {
                        documents(segment, index, info).map(|documents| {
                            for document in documents {
                                let count = usize::try_from(document)
                                    .ok()
                                    .and_then(|document| met.get_mut(document));
                                // A document may have several tags of one condition.
                                if let Some(count) = count.filter(|count| **count == turn) {
                                    *count = turn + 1;
                                }
                            }
                            true
                        })
                    })
                });
                found.map(|()| Among {
                    met,
                    conditions: ranges.len(),
                })
            })
            .collect()
    }

    /// The first entry in `range`.
    pub fn first(&self, range: &Range) -> Result<Option<Vec<u8>>, IndexError> {
        self.page(Window::new(0, 1), |_, segment, page| {
            scan(segment, self.layout.list, range, |entry, info, index| {
                documents(segment, index, info).map(|mut documents| {
                    if documents.next().is_some() {
                        page.offer(entry);
                    }
                    !page.full()
                })
            })
        })
        .map(|entries| entries.into_iter().next())
    }

    /// The record of `key`, if there is one.
    pub fn record(&self, key: &[u8]) -> Result<Option<OwnedBytes>, IndexError> {
        self.find(key)
            .and_then(|found| found.map(stored).transpose())
    }

    /// The document of the record of `key`, if there is one.
    pub fn find(&self, key: &[u8]) -> Result<Option<(&StoreReader, DocId)>, IndexError> {
        let term = Term::from_field_bytes(self.layout.key, key);
        self.searcher
            .segment_readers()
            .iter()
            .zip(&self.stores)
            .map(|(segment, store)| {
                segment
                    .inverted_index(self.layout.key)
                    .map_err(damaged)
                    .and_then(|index| {
                        index
                            .get_term_info(&term)
                            .map_err(damaged)
                            .and_then(|info| {
                                info.map(|info| first(segment, &index, &info)).transpose()
                            })
                    })
                    .map(|found| found.flatten().map(|document| (store, document)))
            })
            .find_map(Result::transpose)
            .transpose()
    }

    /// The first `limit` records whose keys are in `range`, in the order of their keys.
    pub fn records(&self, range: &Range, limit: usize) -> Result<Vec<OwnedBytes>, IndexError> {
        let mut found: Vec<(Vec<u8>, (&StoreReader, DocId))> = Vec::new();
        let read = self
            .searcher
            .segment_readers()
            .iter()
            .zip(&self.stores)
            .try_for_each(|(segment, store)| {
                let enough = found.len().saturating_add(limit);
                scan(segment, self.layout.key, range, |key, info, index| {
                    documents(segment, index, info).map(|mut documents| {
                        let more = found.len() < enough;
                        let document = documents.next().filter(|_| more);
                        found.extend(document.map(|document| (key.to_vec(), (store, document))));
                        more
                    })
                })
            });
        read.and_then(|()| {
            found.sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
            found
                .into_iter()
                .take(limit)
                .map(|(_, at)| stored(at))
                .collect()
        })
    }
}

/// The record of a document in its store.
fn stored((store, document): (&StoreReader, DocId)) -> Result<OwnedBytes, IndexError> {
    store
        .get_document_bytes(document)
        .map_err(damaged)
        .map(|document| {
            let record = record_within(&document);
            document.slice(record)
        })
}
