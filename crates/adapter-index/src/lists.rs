//! Reading the lists and records of an index, which has one segment after a rebuild. It has several
//! when a rebuild was stopped between its commit and its merge, so each is read by itself, and what
//! they give is put in order. No error here can be caused by a test: the checksums of every file are
//! checked before. So the steps are chained, which leaves no region that only a failure reaches.

use std::io;

use application::index::{Direction, IndexError};
use tantivy::columnar::BytesColumn;
use tantivy::directory::OwnedBytes;
use tantivy::postings::{SegmentPostings, TermInfo};
use tantivy::schema::{Field, IndexRecordOption, Term};
use tantivy::store::StoreReader;
use tantivy::{
    DocId, DocSet, InvertedIndexReader, Searcher, SegmentReader, TERMINATED, TantivyError,
};

use crate::layout::{Layout, ORDER_NAME, Range, Record, damaged, entry_parts, record_within};
use crate::search::Remembered;

/// How many blocks of records each reader keeps unpacked, of about 16 KiB. A segment has as many of them as it has
/// readers for its records, times this. With only a few, a listing and the items in it push each other out.
const KEPT_BLOCKS: usize = 8;

/// The same of one who reads all records in their order, who needs each block only once.
const KEPT_IN_ORDER: usize = 1;

/// How many readers a segment has besides the first, for its records.
const MORE_READERS: usize = 7;

/// How many records in a row one reader has, as they are mostly wanted together.
const TOGETHER: DocId = 32;

/// The records of a segment, divided among several readers: each looks into its unpacked blocks one after the
/// other, so fifty visitors at once would wait for each other at a single one, some of them for long.
struct Records {
    first: StoreReader,
    more: Vec<StoreReader>,
}

impl Records {
    fn of(segment: &SegmentReader, kept: usize) -> io::Result<Self> {
        let open = || segment.get_store_reader(kept);
        let more: io::Result<_> = (0..MORE_READERS).map(|_| open()).collect();
        more.and_then(|more| open().map(|first| Self { first, more }))
    }

    /// The reader for `document`.
    fn reader(&self, document: DocId) -> &StoreReader {
        let part = document / TOGETHER;
        let at = part as usize % (MORE_READERS + 1);
        self.more.get(at).unwrap_or(&self.first)
    }
}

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
    range: &Range,
    visit: impl FnMut(&[u8], &TermInfo, &InvertedIndexReader) -> Result<bool, IndexError>,
) -> Result<(), IndexError> {
    scan_towards(segment, field, range, Direction::Ascending, visit)
}

/// [`scan`], in the order of the keys or against it.
fn scan_towards(
    segment: &SegmentReader,
    field: Field,
    (start, end): &Range,
    direction: Direction,
    mut visit: impl FnMut(&[u8], &TermInfo, &InvertedIndexReader) -> Result<bool, IndexError>,
) -> Result<(), IndexError> {
    segment
        .inverted_index(field)
        .map_err(damaged)
        .and_then(|index| {
            let range = index.terms().range().ge(start).le(end);
            let range = match direction {
                Direction::Ascending => range,
                Direction::Descending => range.backward(),
            };
            range.into_stream().map_err(damaged).and_then(|mut keys| {
                let mut going = Ok(true);
                while going == Ok(true) && keys.advance() {
                    going = visit(keys.key(), keys.value(), &index);
                }
                going.map(drop)
            })
        })
}

/// The places of the items of a segment in the order of their kinds: [`Layout::order`].
struct Ordered(BytesColumn);

impl Ordered {
    /// `None` for a segment without items, which has no such column.
    fn new(segment: &SegmentReader) -> Result<Option<Self>, IndexError> {
        let column = segment.fast_fields().bytes(ORDER_NAME);
        column.map_err(damaged).map(|column| column.map(Self))
    }

    /// Offers `page` the entries of `documents` that visitors see at the instant `by`, in order, each
    /// after the bytes `before`.
    fn offer(
        &self,
        documents: impl Iterator<Item = DocId>,
        by: u128,
        before: &[u8],
        page: &mut Page,
    ) -> Result<(), IndexError> {
        // The rank of an entry in the column is its place among the entries.
        let mut ranks: Vec<u64> = documents
            .filter_map(|document| self.0.term_ords(document).next())
            .collect();
        ranks.sort_unstable();
        let (mut entry, mut found) = (Vec::new(), before.to_vec());
        ranks.into_iter().try_for_each(|rank| {
            if page.full() {
                return Ok(());
            }
            entry.clear();
            let read = self.0.ord_to_bytes(rank, &mut entry);
            read.map_err(damaged).map(|_| {
                if entry_parts(&entry).1 <= by {
                    found.truncate(before.len());
                    found.extend_from_slice(&entry);
                    page.offer(&found);
                }
            })
        })
    }
}

/// What comes before the entries of the items that have `tag`, which is in the range `turn`, so that
/// the entries of several segments are in the same order as those of one. No tag of a field starts with
/// another one, so inverted bytes are in reverse order.
fn sorting(turn: u8, tag: &[u8], direction: Direction) -> Vec<u8> {
    let inverted = match direction {
        Direction::Ascending => 0,
        Direction::Descending => 0xFF,
    };
    let tag = tag.iter().map(|byte| byte ^ inverted);
    std::iter::once(turn).chain(tag).collect()
}

/// Whether `segment` has another record than those of the sitemap, whose keys come last.
pub fn has_content(segment: &SegmentReader, key: Field) -> Result<bool, TantivyError> {
    segment.inverted_index(key).and_then(|index| {
        let keys = index.terms().stream().map_err(TantivyError::from);
        keys.map(|mut keys| keys.advance() && !Record::is_of_sitemap(keys.key()))
    })
}

/// One committed state of the index.
pub struct Lists {
    /// The segments that have content. One that has only the sitemap is no part of any list: looking
    /// into it would cost each page something (specs/038-sitemaps-discovery research R1).
    pub segments: Vec<SegmentReader>,
    pub layout: Layout,
    /// The records of each segment.
    stores: Vec<Records>,
    /// What the last search saw of each segment.
    pub remembered: Vec<Remembered>,
}

impl Lists {
    /// The content that `searcher` has.
    pub fn new(searcher: &Searcher) -> Result<Self, TantivyError> {
        Self::of(searcher, true)
    }

    /// The sitemap that `searcher` has.
    pub fn of_sitemap(searcher: &Searcher) -> Result<Self, TantivyError> {
        Self::of(searcher, false)
    }

    /// What `searcher` has in the segments with `content`, or in the others.
    fn of(searcher: &Searcher, content: bool) -> Result<Self, TantivyError> {
        let layout = Layout::new().1;
        let mut segments = Vec::new();
        let read = searcher.segment_readers().iter().try_for_each(|segment| {
            has_content(segment, layout.key).map(|found| {
                segments.extend((found == content).then(|| segment.clone()));
            })
        });
        read.and_then(|()| Self::over(segments, layout, KEPT_BLOCKS))
    }

    /// The same content, with records of its own, for one who reads much of it in order.
    pub fn apart(&self) -> Result<Self, TantivyError> {
        Self::over(self.segments.clone(), Layout::new().1, KEPT_IN_ORDER)
    }

    fn over(
        segments: Vec<SegmentReader>,
        layout: Layout,
        kept: usize,
    ) -> Result<Self, TantivyError> {
        let stores: Result<Vec<_>, _> = { segments.iter() }
            .map(|segment| Records::of(segment, kept))
            .collect();
        stores.map_err(TantivyError::from).map(|stores| Self {
            remembered: stores.iter().map(|_| Remembered::default()).collect(),
            segments,
            layout,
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
        let segments = &self.segments;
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
    /// earlier, as [`crate::layout::ascending`] writes it.
    pub fn listed(
        &self,
        range: &Range,
        by: u128,
        window: Window,
    ) -> Result<Vec<Vec<u8>>, IndexError> {
        self.page(window, |_, segment, page| {
            scan(segment, self.layout.list, range, |entry, info, index| {
                let seen = entry_parts(entry).1 <= by;
                // Without deleted documents, there is nothing to look up.
                let held = if seen && segment.has_deletes() {
                    documents(segment, index, info).map(|mut documents| documents.next().is_some())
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
                let among = among.get(at);
                Ordered::new(segment).and_then(|ordered| {
                    // Without the column, the segment has no items.
                    ordered.zip(among).map_or(Ok(()), |(ordered, among)| {
                        let documents = segment.doc_ids_alive();
                        let documents = documents.filter(|document| among.holds(*document));
                        ordered.offer(documents, by, &[], page)
                    })
                })
            })
        })
    }

    /// The part `window` of the items that visitors see at the instant `by`, that have every one of
    /// `tags`, and that have a tag in one of `ranges`: in the order of the ranges, in each in the
    /// order of the tags or against it, and those of one tag in the order of their kind. An item has
    /// at most one such tag.
    pub fn by_tag(
        &self,
        ranges: &[(Range, Direction)],
        by: u128,
        tags: &[Range],
        window: Window,
    ) -> Result<Vec<Vec<u8>>, IndexError> {
        let among = self.among(tags);
        among.and_then(|among| {
            self.page(window, |at, segment, page| {
                let among = among.get(at).filter(|_| !tags.is_empty());
                Ordered::new(segment).and_then(|ordered| {
                    ordered.map_or(Ok(()), |ordered| {
                        ranges.iter().zip(0_u8..).try_for_each(|(range, turn)| {
                            let (range, direction) = range;
                            let field = self.layout.tag;
                            scan_towards(segment, field, range, *direction, |tag, info, index| {
                                let before = sorting(turn, tag, *direction);
                                documents(segment, index, info)
                                    .and_then(|documents| {
                                        let documents = documents.filter(|document| {
                                            among.is_none_or(|among| among.holds(*document))
                                        });
                                        ordered.offer(documents, by, &before, page)
                                    })
                                    .map(|()| !page.full())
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
        self.segments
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

    /// The entry in `range` that is next to `place`, which is in it too, after it or before it.
    pub fn beside(
        &self,
        (start, end): &Range,
        place: &[u8],
        direction: Direction,
    ) -> Result<Option<Vec<u8>>, IndexError> {
        let range = match direction {
            Direction::Ascending => (place.to_vec(), end.clone()),
            Direction::Descending => (start.clone(), place.to_vec()),
        };
        let nearest = self.segments.iter().map(|segment| {
            let mut nearest = None;
            let field = self.layout.list;
            scan_towards(segment, field, &range, direction, |entry, info, index| {
                documents(segment, index, info).map(|mut documents| {
                    if entry != place && documents.next().is_some() {
                        nearest = Some(entry.to_vec());
                    }
                    nearest.is_none()
                })
            })
            .map(|()| nearest)
        });
        let nearest: Result<Vec<_>, _> = nearest.collect();
        nearest.map(|nearest| {
            let nearest = nearest.into_iter().flatten();
            match direction {
                Direction::Ascending => nearest.min(),
                Direction::Descending => nearest.max(),
            }
        })
    }

    /// The record of `key`, if there is one.
    pub fn record(&self, key: &[u8]) -> Result<Option<OwnedBytes>, IndexError> {
        self.find(key)
            .and_then(|found| found.map(stored).transpose())
    }

    /// The document of the record of `key`, if there is one.
    pub fn find(&self, key: &[u8]) -> Result<Option<(&StoreReader, DocId)>, IndexError> {
        let term = Term::from_field_bytes(self.layout.key, key);
        self.segments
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
                    .map(|found| {
                        found
                            .flatten()
                            .map(|document| (store.reader(document), document))
                    })
            })
            .find_map(Result::transpose)
            .transpose()
    }

    /// The keys in `range`, in the order of the segments.
    pub fn keys(&self, range: &Range) -> Result<Vec<Vec<u8>>, IndexError> {
        let mut keys = Vec::new();
        let mut segments = self.segments.iter();
        let read = segments.try_for_each(|segment| {
            scan(segment, self.layout.key, range, |key, _, _| {
                keys.push(key.to_vec());
                Ok(true)
            })
        });
        read.map(|()| keys)
    }

    /// The first `limit` records whose keys are in `range`, in the order of their keys.
    pub fn records(&self, range: &Range, limit: usize) -> Result<Vec<OwnedBytes>, IndexError> {
        let mut found: Vec<(Vec<u8>, (&StoreReader, DocId))> = Vec::new();
        let read =
            self.segments
                .iter()
                .zip(&self.stores)
                .try_for_each(|(segment, store)| {
                    let enough = found.len().saturating_add(limit);
                    scan(segment, self.layout.key, range, |key, info, index| {
                        documents(segment, index, info).map(|mut documents| {
                            let more = found.len() < enough;
                            let document = documents.next().filter(|_| more);
                            found.extend(document.map(|document| {
                                (key.to_vec(), (store.reader(document), document))
                            }));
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
