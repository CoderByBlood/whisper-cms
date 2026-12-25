//! Searches by words (specs/030-site-search research R8 to R10). The index finds which items have what
//! is sought, and how often; `domain::search` says how well they match. Everything counts only the items
//! that visitors see: `tantivy`'s own numbers, which are of all documents, are never used.
//!
//! As in [`crate::lists`], no failure here can be caused by a test, so the steps are chained.

use std::collections::BTreeSet;
use std::ops::{Bound, RangeBounds};
use std::sync::{Arc, Mutex, PoisonError};

use application::index::IndexError;
use domain::search::{Form, Part, Scale, Score, SearchTerms, Sought, Standing, Stem, Times, Word};
use tantivy::columnar::BytesColumn;
use tantivy::postings::{Postings, SegmentPostings, TermInfo};
use tantivy::schema::{Field, IndexRecordOption};
use tantivy::{DocId, DocSet, InvertedIndexReader, SegmentReader, TERMINATED};

use crate::layout::{
    ADDRESS_NAME, DATE_NAME, LENGTH_NAME, ORDER_NAME, Range, SINCE_NAME, beginning_range, damaged,
    written_range,
};
use crate::lists::{Lists, Window, scan};

/// The items of one kind that a search is among.
pub struct Kind {
    /// The entries of the kind's items in their order.
    pub order: Range,
    /// The lists that an item has to be in.
    pub lists: Vec<Range>,
    /// The tags that an item has to have.
    pub tags: Vec<Range>,
}

/// What is asked for.
pub struct Asked<'a> {
    pub terms: &'a SearchTerms,
    /// The moment, as [`crate::layout::ascending`] writes it.
    pub by: u128,
    pub kinds: Vec<Kind>,
    pub by_date: bool,
    pub window: Window,
}

/// What an item found is, by the entry of its address, and how well it matches.
type Found = (Vec<u8>, Score);

/// A document that visitors do not see.
const UNSEEN: usize = usize::MAX;

/// An item that visitors see, by what is read of it for every search. A key of a column is given by its
/// number, which is in the order of the keys.
struct Shown {
    document: DocId,
    /// How many words it has.
    length: u64,
    order: Option<u64>,
    date: Option<u64>,
    address: u64,
}

/// The items of one segment that visitors see at some moment. Each has a number, its place among them.
#[derive(Default)]
pub struct Visible {
    /// The last instant that items are seen from. Until the next has come, the same items are seen.
    until: Option<Bound<u64>>,
    /// For each document, the number of the item.
    numbers: Vec<usize>,
    items: Vec<Shown>,
}

/// What the last search saw of a segment. Reading it for each would take longer than most searches do.
pub type Remembered = Mutex<Option<Arc<Visible>>>;

/// The items of one segment that a search is among.
struct Seen<'a> {
    segment: &'a SegmentReader,
    visible: Arc<Visible>,
}

/// The numbers of the keys of `column` in `range`.
fn numbers_in(column: &BytesColumn, range: &Range) -> Result<(Bound<u64>, Bound<u64>), IndexError> {
    let (start, end) = (Bound::Included(&range.0), Bound::Included(&range.1));
    column
        .dictionary()
        .term_bounds_to_ord(start, end)
        .map_err(damaged)
}

/// The column `name` of `segment`; `None` when no document of it has a value there.
fn column(segment: &SegmentReader, name: &str) -> Result<Option<BytesColumn>, IndexError> {
    segment.fast_fields().bytes(name).map_err(damaged)
}

impl Visible {
    /// The items of `segment` whose number in `since` is in `visible`.
    fn read(
        segment: &SegmentReader,
        since: &BytesColumn,
        visible: (Bound<u64>, Bound<u64>),
    ) -> Result<Self, IndexError> {
        let columns: Result<Vec<_>, _> = [ORDER_NAME, DATE_NAME, ADDRESS_NAME]
            .iter()
            .map(|name| column(segment, name))
            .collect();
        let lengths = segment.fast_fields().u64(LENGTH_NAME).map_err(damaged);
        columns.and_then(|columns| {
            lengths.map(|lengths| {
                let ordinal = |at: usize, document: DocId| {
                    let column = columns.get(at).and_then(Option::as_ref);
                    column.and_then(|column| column.ords().first(document))
                };
                let mut numbers = vec![UNSEEN; as_index(segment.max_doc())];
                let mut items = Vec::new();
                for document in segment.doc_ids_alive() {
                    let from = since.ords().first(document);
                    if from.is_none_or(|from| !visible.contains(&from)) {
                        continue;
                    }
                    for number in numbers.iter_mut().skip(as_index(document)).take(1) {
                        *number = items.len();
                    }
                    items.push(Shown {
                        document,
                        length: lengths.first(document).unwrap_or_default(),
                        order: ordinal(0, document),
                        date: ordinal(1, document),
                        address: ordinal(2, document).unwrap_or_default(),
                    });
                }
                Self {
                    until: Some(visible.1),
                    numbers,
                    items,
                }
            })
        })
    }
}

impl<'a> Seen<'a> {
    /// The items of `segment` that visitors see at `by`: what is `remembered`, if it is still right.
    fn new(
        segment: &'a SegmentReader,
        remembered: &Remembered,
        by: u128,
    ) -> Result<Self, IndexError> {
        let until = (Vec::new(), by.to_be_bytes().to_vec());
        column(segment, SINCE_NAME)
            .and_then(|since| {
                let visible = since.map(|since| {
                    numbers_in(&since, &until).and_then(|visible| {
                        // Others who search wait, as they would have to read the same.
                        let mut last = remembered.lock().unwrap_or_else(PoisonError::into_inner);
                        let same = last.as_ref().filter(|last| last.until == Some(visible.1));
                        same.map_or_else(
                            || Visible::read(segment, &since, visible).map(Arc::new),
                            |same| Ok(Arc::clone(same)),
                        )
                        .inspect(|visible| *last = Some(Arc::clone(visible)))
                    })
                });
                // A segment without the column has no words.
                visible.transpose().map(Option::unwrap_or_default)
            })
            .map(|visible| Self { segment, visible })
    }

    /// The number of the item of `document`, if visitors see it.
    fn number(&self, document: DocId) -> Option<usize> {
        let number = self.visible.numbers.get(as_index(document)).copied();
        number.filter(|number| *number != UNSEEN)
    }

    /// Shows `visit` each visible item of `postings`, which are at it.
    fn each(&self, mut postings: SegmentPostings, mut visit: impl FnMut(usize, &SegmentPostings)) {
        while postings.doc() != TERMINATED {
            if let Some(number) = self.number(postings.doc()) {
                visit(number, &postings);
            }
            postings.advance();
        }
    }

    /// Shows `visit` the postings of each key of `field` in `range`.
    fn keys(
        &self,
        field: Field,
        range: &Range,
        option: IndexRecordOption,
        mut visit: impl FnMut(&[u8], SegmentPostings),
    ) -> Result<(), IndexError> {
        scan(self.segment, field, range, |key, info, index| {
            postings(index, info, option).map(|postings| {
                visit(key, postings);
                true
            })
        })
    }

    /// The postings of `text` in `field`, if a document has it.
    fn postings(
        &self,
        field: Field,
        text: &str,
        option: IndexRecordOption,
    ) -> Result<Option<SegmentPostings>, IndexError> {
        let index = self.segment.inverted_index(field).map_err(damaged);
        index.and_then(|index| {
            let info = index.terms().get(text).map_err(damaged);
            info.and_then(|info| info.map(|info| postings(&index, &info, option)).transpose())
        })
    }

    /// The stems with which visible items have `word` written with accents.
    fn written(&self, field: Field, word: &Word) -> Result<BTreeSet<String>, IndexError> {
        let mut stems = BTreeSet::new();
        let range = written_range(word);
        self.keys(field, &range, IndexRecordOption::Basic, |key, postings| {
            let mut visible = false;
            self.each(postings, |_, _| visible = true);
            // The key is the word, a NUL, and the stem.
            let stem = key.get(range.0.len()..).filter(|_| visible);
            let stem = stem.and_then(|stem| std::str::from_utf8(stem).ok());
            stems.extend(stem.map(str::to_owned));
        })
        .map(|()| stems)
    }

    /// How often each item has the word of `form`, and words of its stems and of `stems`.
    fn word(
        &self,
        lists: &Lists,
        form: &Form,
        stems: &BTreeSet<String>,
    ) -> Result<Vec<Times>, IndexError> {
        // Until the end, `forms` has the most of any stem.
        let mut counted = vec![Times::default(); self.visible.items.len()];
        let freqs = IndexRecordOption::WithFreqs;
        let typed = (0_usize..)
            .zip(lists.layout.words)
            .try_for_each(|(place, field)| {
                let postings = self.postings(field, form.word().as_str(), freqs);
                postings.map(|postings| {
                    let count = |number: usize, postings: &SegmentPostings| {
                        let one = counted.get_mut(number).into_iter();
                        for typed in one.filter_map(|one| one.typed.get_mut(place)) {
                            *typed = postings.term_freq();
                        }
                    };
                    if let Some(postings) = postings {
                        self.each(postings, count);
                    }
                })
            });
        let own = form.stems().iter().map(Stem::as_str);
        let stems: BTreeSet<&str> = own.chain(stems.iter().map(String::as_str)).collect();
        typed
            .and_then(|()| {
                (0_usize..)
                    .zip(lists.layout.stems)
                    .try_for_each(|(place, field)| {
                        stems.iter().try_for_each(|stem| {
                            self.postings(field, stem, freqs).map(|postings| {
                                let count = |number: usize, postings: &SegmentPostings| {
                                    let one = counted.get_mut(number).into_iter();
                                    for most in one.filter_map(|one| one.forms.get_mut(place)) {
                                        *most = postings.term_freq().max(*most);
                                    }
                                };
                                if let Some(postings) = postings {
                                    self.each(postings, count);
                                }
                            })
                        })
                    })
            })
            .map(|()| {
                for Times { typed, forms } in &mut counted {
                    for (forms, typed) in forms.iter_mut().zip(typed) {
                        *forms = forms.saturating_sub(*typed);
                    }
                }
                counted
            })
    }

    /// How often each item has the phrase of `parts`.
    fn phrase(&self, lists: &Lists, parts: &[Part]) -> Result<Vec<Times>, IndexError> {
        let mut times = vec![Times::default(); self.visible.items.len()];
        (0_usize..)
            .zip(lists.layout.words)
            .try_for_each(|(place, field)| {
                let mut found = |number: usize, often: u32| {
                    let one = times.get_mut(number).into_iter();
                    for typed in one.filter_map(|one| one.typed.get_mut(place)) {
                        *typed += often;
                    }
                };
                match parts {
                    // Each occurrence is one of the phrase, wherever it is.
                    [Part::Word(word)] => self
                        .postings(field, word.as_str(), IndexRecordOption::WithFreqs)
                        .map(|postings| {
                            if let Some(postings) = postings {
                                self.each(postings, |number, postings| {
                                    found(number, postings.term_freq());
                                });
                            }
                        }),
                    [Part::Beginning(word)] => {
                        let (range, freqs) = (beginning_range(word), IndexRecordOption::WithFreqs);
                        self.keys(field, &range, freqs, |_, postings| {
                            self.each(postings, |number, postings| {
                                found(number, postings.term_freq());
                            });
                        })
                    }
                    _ => self.in_a_row(field, parts, found),
                }
            })
            .map(|()| times)
    }

    /// Shows `found` how often each item has `parts` one after the other in `field`.
    fn in_a_row(
        &self,
        field: Field,
        parts: &[Part],
        mut found: impl FnMut(usize, u32),
    ) -> Result<(), IndexError> {
        let placed = IndexRecordOption::WithFreqsAndPositions;
        let words: Result<Option<Vec<(u32, SegmentPostings)>>, IndexError> = (0_u32..)
            .zip(parts)
            .filter_map(|(at, part)| match part {
                Part::Word(word) => Some((at, word)),
                Part::Beginning(_) => None,
            })
            .map(|(at, word)| {
                let postings = self.postings(field, word.as_str(), placed);
                postings.map(|postings| postings.map(|postings| (at, postings)))
            })
            .collect();
        words.and_then(|words| {
            let mut words = words.unwrap_or_default();
            words.sort_by_key(|(_, postings)| postings.doc_freq());
            // Without one of the words, nobody has the phrase.
            let Some(((at, rarest), others)) = words.split_first_mut() else {
                return Ok(());
            };
            // Where each phrase begins that has all words, item by item.
            let mut begun: Vec<(usize, Vec<u32>)> = Vec::new();
            let mut positions = Vec::new();
            while rarest.doc() != TERMINATED {
                let document = rarest.doc();
                let number = self.number(document);
                let together =
                    number.filter(|_| others.iter_mut().all(|(_, other)| reaches(other, document)));
                if let Some(number) = together {
                    rarest.positions(&mut positions);
                    let begins = positions.iter().filter_map(|one| one.checked_sub(*at));
                    let mut begins: Vec<u32> = begins.collect();
                    for (at, other) in others.iter_mut() {
                        if !begins.is_empty() {
                            other.positions(&mut positions);
                            keep(&mut begins, *at, &positions);
                        }
                    }
                    if !begins.is_empty() {
                        begun.push((number, begins));
                    }
                }
                rarest.advance();
            }
            let last = u32::try_from(parts.len().saturating_sub(1)).unwrap_or(u32::MAX);
            let ends = match parts.last() {
                Some(Part::Beginning(word)) if !begun.is_empty() => {
                    self.ending(field, word, last, &mut begun)
                }
                _ => Ok(()),
            };
            ends.map(|()| {
                for (number, begins) in begun {
                    found(number, u32::try_from(begins.len()).unwrap_or(u32::MAX));
                }
            })
        })
    }

    /// Keeps of `begun` what has a word that begins with `word` at the place `at` of the phrase.
    fn ending(
        &self,
        field: Field,
        word: &Word,
        at: u32,
        begun: &mut [(usize, Vec<u32>)],
    ) -> Result<(), IndexError> {
        let mut ends: Vec<Vec<u32>> = vec![Vec::new(); begun.len()];
        let placed = IndexRecordOption::WithFreqsAndPositions;
        self.keys(field, &beginning_range(word), placed, |_, mut postings| {
            let mut positions = Vec::new();
            for ((number, _), ends) in begun.iter().zip(&mut ends) {
                let item = self.visible.items.get(*number);
                let document = item.map_or(TERMINATED, |item| item.document);
                if reaches(&mut postings, document) {
                    postings.positions(&mut positions);
                    ends.extend_from_slice(&positions);
                }
            }
        })
        .map(|()| {
            for ((_, begins), ends) in begun.iter_mut().zip(&mut ends) {
                ends.sort_unstable();
                keep(begins, at, ends);
            }
        })
    }
}

/// `document` as a place in a list.
fn as_index(document: DocId) -> usize {
    usize::try_from(document).unwrap_or(usize::MAX)
}

/// The postings of the key of `info`.
fn postings(
    index: &InvertedIndexReader,
    info: &TermInfo,
    option: IndexRecordOption,
) -> Result<SegmentPostings, IndexError> {
    index
        .read_postings_from_terminfo(info, option)
        .map_err(damaged)
}

/// Moves `postings` to `document`, and says whether they have it. They never move back.
fn reaches(postings: &mut SegmentPostings, document: DocId) -> bool {
    if postings.doc() < document {
        postings.seek(document);
    }
    postings.doc() == document
}

/// Keeps the places in `begins` that are `at` before one of `positions`, both in order.
fn keep(begins: &mut Vec<u32>, at: u32, positions: &[u32]) {
    let mut positions = positions.iter().peekable();
    begins.retain(|begin| {
        let wanted = begin.saturating_add(at);
        while positions.next_if(|position| **position < wanted).is_some() {}
        positions.peek() == Some(&&wanted)
    });
}

impl Lists {
    /// The page of what `asked` finds, and how many it finds in all.
    pub fn search(&self, asked: &Asked<'_>) -> Result<(Vec<Found>, u64), IndexError> {
        if asked.terms.sought().is_empty() {
            return Ok((Vec::new(), 0));
        }
        let segments = self.searcher.segment_readers().iter();
        let seen: Result<Vec<Seen<'_>>, _> = segments
            .zip(&self.remembered)
            .map(|(segment, remembered)| Seen::new(segment, remembered, asked.by))
            .collect();
        seen.and_then(|seen| {
            let sought: Result<Vec<Vec<Vec<Times>>>, _> = asked
                .terms
                .sought()
                .iter()
                .map(|sought| self.times(&seen, sought))
                .collect();
            sought.and_then(|sought| {
                let out: Result<Vec<Vec<Vec<Times>>>, _> = asked
                    .terms
                    .left_out()
                    .iter()
                    .map(|parts| seen.iter().map(|seen| seen.phrase(self, parts)).collect())
                    .collect();
                out.and_then(|out| {
                    self.wanted(&seen, &asked.kinds)
                        .and_then(|wanted| found(asked, &seen, &sought, &out, &wanted))
                })
            })
        })
    }

    /// How often each item of each of `segments` has `sought`.
    fn times(&self, segments: &[Seen<'_>], sought: &Sought) -> Result<Vec<Vec<Times>>, IndexError> {
        match sought {
            Sought::Phrase(parts) => segments
                .iter()
                .map(|seen| seen.phrase(self, parts))
                .collect(),
            Sought::Word(form) => {
                let stems: Result<Vec<BTreeSet<String>>, _> = segments
                    .iter()
                    .map(|seen| seen.written(self.layout.written, form.word()))
                    .collect();
                stems.and_then(|stems| {
                    let stems = stems.into_iter().flatten().collect();
                    let segments = segments.iter();
                    segments.map(|seen| seen.word(self, form, &stems)).collect()
                })
            }
        }
    }

    /// For each item of each of `segments`, whether it is among `kinds`.
    fn wanted(&self, segments: &[Seen<'_>], kinds: &[Kind]) -> Result<Vec<Vec<bool>>, IndexError> {
        let mut wanted: Vec<Vec<bool>> = segments
            .iter()
            .map(|seen| vec![false; seen.visible.items.len()])
            .collect();
        kinds
            .iter()
            .try_for_each(|kind| {
                let lists = self.within(self.layout.list, &kind.lists);
                let both = lists.and_then(|lists| {
                    let tags = self.within(self.layout.tag, &kind.tags);
                    tags.map(|tags| lists.into_iter().zip(tags))
                });
                both.and_then(|both| {
                    let mut segments = segments.iter().zip(&mut wanted).zip(both);
                    segments.try_for_each(|((seen, wanted), (lists, tags))| {
                        column(seen.segment, ORDER_NAME).and_then(|order| {
                            order.map_or(Ok(()), |order| {
                                numbers_in(&order, &kind.order).map(|of_kind| {
                                    for (wanted, item) in wanted.iter_mut().zip(&seen.visible.items)
                                    {
                                        let document = item.document;
                                        *wanted |= item
                                            .order
                                            .is_some_and(|place| of_kind.contains(&place))
                                            && (kind.lists.is_empty() || lists.holds(document))
                                            && (kind.tags.is_empty() || tags.holds(document));
                                    }
                                })
                            })
                        })
                    })
                })
            })
            .map(|()| wanted)
    }
}

/// The page that `asked` asks for of the items of `segments`: those that are `wanted`, have all that is
/// `sought`, and nothing that is left `out`; and how many there are.
fn found(
    asked: &Asked<'_>,
    segments: &[Seen<'_>],
    sought: &[Vec<Vec<Times>>],
    out: &[Vec<Vec<Times>>],
    wanted: &[Vec<bool>],
) -> Result<(Vec<Found>, u64), IndexError> {
    let count = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
    let items = || segments.iter().flat_map(|seen| &seen.visible.items);
    let scale = Scale {
        items: items().map(|_| 1).sum(),
        words: items().map(|item| item.length).sum(),
    };
    let rarities: Vec<u64> = sought
        .iter()
        .map(|times| {
            let having = times.iter().flatten().filter(|times| !times.is_none());
            scale.rarity(count(having.count()))
        })
        .collect();
    // By date, all match equally.
    let ranked = |score: Score| {
        if asked.by_date {
            Score::default()
        } else {
            score
        }
    };
    let mut total = 0_u64;
    let mut best = Vec::new();
    let Window { skip, take } = asked.window;
    let read = segments
        .iter()
        .zip(wanted)
        .enumerate()
        .try_for_each(|(at, (seen, wanted))| {
            let of = |all: &[Vec<Vec<Times>>], thing: usize, number: usize| {
                let times = all.get(thing).and_then(|times| times.get(at));
                let times = times.and_then(|times| times.get(number));
                times.copied().unwrap_or_default()
            };
            let items = seen.visible.items.iter().zip(wanted).enumerate();
            let matching = items.filter_map(|(number, (item, wanted))| {
                let matches = *wanted
                    && (0..sought.len()).all(|thing| !of(sought, thing, number).is_none())
                    && (0..out.len()).all(|thing| of(out, thing, number).is_none());
                matches.then_some((number, item))
            });
            let scored = matching.map(|(number, item)| {
                let scores = rarities.iter().enumerate().map(|(thing, rarity)| {
                    scale.score(*rarity, &of(sought, thing, number), item.length)
                });
                (item, scores.fold(Score::default(), Score::and))
            });
            let scored: Vec<(&Shown, Score)> = scored.collect();
            total += count(scored.len());
            let columns = column(seen.segment, DATE_NAME).and_then(|dates| {
                column(seen.segment, ADDRESS_NAME).map(|addresses| (dates, addresses))
            });
            columns.and_then(|(dates, addresses)| {
                // Without the column, the segment has no items.
                addresses.map_or(Ok(()), |addresses| {
                    let mut standings: Vec<_> = scored
                        .into_iter()
                        .map(|(item, score)| {
                            let Shown { date, address, .. } = *item;
                            let standing = Standing::by_match(ranked(score), date, address);
                            (standing, date, address, score)
                        })
                        .collect();
                    // The first of all are among the first of each. One segment skips by itself.
                    let end = skip.saturating_add(take);
                    if end < standings.len() {
                        standings.select_nth_unstable_by(end, |one, other| one.0.cmp(&other.0));
                        standings.truncate(end);
                    }
                    standings.sort_unstable_by_key(|one| one.0);
                    let skipped = if segments.len() == 1 { skip } else { 0 };
                    standings
                        .into_iter()
                        .skip(skipped)
                        .try_for_each(|(_, date, address, score)| {
                            let date = date.zip(dates.as_ref());
                            let date = date.map(|(date, dates)| bytes(dates, date)).transpose();
                            date.and_then(|date| {
                                bytes(&addresses, address).map(|address| {
                                    best.push((
                                        Standing::by_match(ranked(score), date, address.clone()),
                                        (address, score),
                                    ));
                                })
                            })
                        })
                })
            })
        });
    read.map(|()| {
        best.sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
        let skipped = if segments.len() == 1 { 0 } else { skip };
        let page = best.into_iter().skip(skipped).take(take);
        (page.map(|(_, found)| found).collect(), total)
    })
}

/// The key of `column` whose number is `ordinal`.
fn bytes(column: &BytesColumn, ordinal: u64) -> Result<Vec<u8>, IndexError> {
    let mut key = Vec::new();
    column
        .ord_to_bytes(ordinal, &mut key)
        .map_err(damaged)
        .map(|_| key)
}
