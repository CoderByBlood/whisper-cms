//! A reader: one committed state, which stays as it is while later rebuilds commit.

use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    self, Among, Around, Condition, ContentIndex, Direction, FieldQuery, FormerAddress, IndexBuild,
    IndexError, IndexedItem, IndexedTerm, Matches, RecordName, RecordState, Search, StoredContent,
    Test, decode_build, decode_content, decode_former, decode_item, decode_redirect, decode_state,
    decode_target, decode_term,
};
use domain::address::{AddressKey, Target};
use domain::content::PatternName;
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentType, FieldName, Slug, Sticky, TaxonomySlug, TermId,
};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use jiff::Timestamp;

use crate::layout::{
    Range, Record, addressed_item, all_range, ascending, asked_range, asking_item, author_range,
    between_range, children_range, damaged, date_range, entry_parts, every, item_key, record_key,
    redirects_after, schedule_after, scheduled_instant, seen, slug_range, sorted_tags,
    sticky_range, taxonomy_range, term_key, term_range, term_tag, test_range, visible_entries,
};
use crate::lists::{Lists, Window};
use crate::search::{Asked, Kind};

/// The bound of a list that has hidden items too.
const EVER: u128 = u128::MAX;

/// The index as it was committed when this reader was opened.
pub struct SiteReader {
    lists: Lists,
    build: IndexBuild,
}

impl std::fmt::Debug for SiteReader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteReader")
            .field("build", &self.build)
            .finish_non_exhaustive()
    }
}

/// The number of the queryable field `name` of `declared`, and whether it is a list.
fn queryable(declared: &ContentType, name: &FieldName) -> Option<(u8, bool)> {
    declared
        .queryable()
        .find(|(_, field)| field.name() == name)
        .map(|(number, field)| (number, field.options().list))
}

impl SiteReader {
    /// The item `id` as its record of the sort `record` has it.
    fn item(&self, record: Record, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        let record = self.lists.record(&record_key(record, &item_key(id)));
        record.and_then(|record| {
            record
                .map(|record| decode_item(&record, &self.build.types))
                .transpose()
        })
    }

    /// A reader of `lists`, once its build record is found and of this schema.
    pub(crate) fn new(lists: Lists) -> Result<Self, IndexError> {
        lists
            .record(&record_key(Record::Build, &[]))
            .and_then(|record| record.ok_or(IndexError::Missing))
            .and_then(|record| decode_build(&record))
            .map(|build| Self { lists, build })
    }

    /// Another reader of the same state, for one who reads much of it: readers wait for each other at the records
    /// that they keep unpacked, and these two have their own.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn apart(&self) -> Result<Self, IndexError> {
        self.lists.apart().map_err(damaged).map(|lists| Self {
            lists,
            build: self.build.clone(),
        })
    }

    /// Whether `kind` is one of the index's dated kinds.
    fn dated(&self, kind: ContentKind) -> bool {
        self.build.types.is_hierarchical(kind) == Some(false)
    }

    /// The tests of `conditions` with the numbers of their fields in `declared`. `None` when one is on a
    /// field that is not queryable, or that is not for a list where the field is one: it matches nothing.
    fn tests<'a>(
        declared: &ContentType,
        conditions: &'a [Condition],
    ) -> Option<Vec<(u8, &'a Test)>> {
        let tests = conditions.iter().map(|condition| {
            let contains = matches!(condition.test, Test::Contains(_));
            queryable(declared, &condition.field)
                .filter(|(_, list)| *list == contains)
                .map(|(number, _)| (number, &condition.test))
        });
        tests.collect()
    }

    /// Which items of `kind` are `among` those that a search is about; `None` for none.
    fn among(&self, moment: Timestamp, kind: ContentKind, among: Among<'_>) -> Option<Kind> {
        let (mut lists, mut tags) = (Vec::new(), Vec::new());
        match among {
            Among::All => {}
            Among::Term(id) => {
                let tag = term_tag(kind, &term_key(id));
                tags.push((tag.clone(), tag));
            }
            // A hierarchical kind has no such list.
            Among::Author(author) => lists.push(author_range(kind, author, moment)),
            Among::Between(..) if !self.dated(kind) => return None,
            Among::Between(from, until) => lists.push(between_range(kind, moment, from, until)),
            Among::Fields(conditions) => {
                let declared = self.build.types.get(kind);
                let tests = declared.and_then(|declared| Self::tests(declared, conditions));
                let tests = tests?.into_iter();
                tags.extend(tests.map(|(number, test)| test_range(kind, number, test)));
            }
        }
        Some(Kind {
            order: all_range(kind),
            lists,
            tags,
        })
    }

    /// Whether the index holds the term `id`.
    fn has_term(&self, id: &TermId) -> Result<bool, IndexError> {
        self.lists
            .find(&record_key(Record::Term, term_key(id).as_bytes()))
            .map(|found| found.is_some())
    }

    /// The items of `kind` that `entries` are about. A rebuild writes only valid paths.
    fn ids(
        kind: ContentKind,
        entries: Result<Vec<Vec<u8>>, IndexError>,
    ) -> Result<Vec<ContentId>, IndexError> {
        entries.and_then(|entries| {
            entries
                .iter()
                .map(|entry| {
                    std::str::from_utf8(entry_parts(entry).0)
                        .map_err(damaged)
                        .and_then(|path| ContentPath::new(path).map_err(damaged))
                        .map(|path| ContentId::new(kind, path))
                })
                .collect()
        })
    }

    /// The part `window` of the items of `kind` in `range` that visitors see at `by`.
    fn listed(
        &self,
        kind: ContentKind,
        range: &Range,
        by: u128,
        window: Window,
    ) -> Result<Vec<ContentId>, IndexError> {
        Self::ids(kind, self.lists.listed(range, by, window))
    }
}

impl ContentIndex for SiteReader {
    fn build(&self) -> &IndexBuild {
        &self.build
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.item(Record::Item, id)
    }

    fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.item(Record::Facts, id)
    }

    fn content(&self, id: &ContentId) -> Result<Option<StoredContent>, IndexError> {
        self.lists
            .record(&record_key(Record::Content, &item_key(id)))
            .and_then(|record| record.map(|record| decode_content(&record)).transpose())
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        let range = slug_range(kind, parent, slug);
        self.listed(kind, &range, EVER, Window::new(0, 1))
            .and_then(|found| found.first().map_or(Ok(None), |id| self.get(id)))
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.listed(kind, &date_range(kind), EVER, Window::new(offset, limit))
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<Timestamp>,
    ) -> Result<Vec<ContentId>, IndexError> {
        // A dated kind's items are listed as if at its top, and are no one's children.
        let limit = if self.dated(kind) { 0 } else { u64::MAX };
        let range = children_range(kind, parent);
        self.listed(
            kind,
            &range,
            at.map_or(EVER, ascending),
            Window::new(0, limit),
        )
    }

    fn visible(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let limit = if self.dated(kind) { limit } else { 0 };
        let range = match which {
            Sticky::Any => seen(all_range(kind), moment),
            Sticky::Only => sticky_range(kind, true, moment),
            Sticky::Not => sticky_range(kind, false, moment),
        };
        self.listed(kind, &range, ascending(moment), Window::new(offset, limit))
    }

    fn visible_count(&self, moment: Timestamp, kind: ContentKind) -> Result<u64, IndexError> {
        if self.dated(kind) {
            let range = seen(all_range(kind), moment);
            self.lists.counted(&range, ascending(moment))
        } else {
            Ok(0)
        }
    }

    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError> {
        self.lists
            .first(&schedule_after(after))
            .and_then(|entry| entry.map(|entry| scheduled_instant(&entry)).transpose())
    }

    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError> {
        self.lists
            .records(&taxonomy_range(taxonomy), usize::MAX)
            .and_then(|records| records.iter().map(|record| decode_term(record)).collect())
    }

    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError> {
        self.lists
            .record(&record_key(Record::Term, term_key(id).as_bytes()))
            .and_then(|record| record.map(|record| decode_term(&record)).transpose())
    }

    fn term_items(
        &self,
        moment: Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.has_term(term).and_then(|known| {
            let limit = if known { limit } else { 0 };
            let list = term_range(kind, term);
            let range = if self.dated(kind) {
                seen(list, moment)
            } else {
                list
            };
            self.listed(kind, &range, ascending(moment), Window::new(offset, limit))
        })
    }

    fn filtered(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        if let [term] = terms {
            let limit = if self.dated(kind) { limit } else { 0 };
            return self.term_items(moment, term, kind, offset, limit);
        }
        let known: Result<Vec<_>, _> = terms.iter().map(|term| self.has_term(term)).collect();
        known.and_then(|known| {
            let all = !known.is_empty() && known.iter().all(|known| *known) && self.dated(kind);
            let tags: Vec<Range> = terms
                .iter()
                .map(|term| term_tag(kind, &term_key(term)))
                .map(|tag| (tag.clone(), tag))
                .collect();
            let window = Window::new(offset, if all { limit } else { 0 });
            Self::ids(kind, self.lists.matching(ascending(moment), &tags, window))
        })
    }

    fn query(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let Some(declared) = self.build.types.get(kind) else {
            return Ok(Vec::new());
        };
        let Some(tests) = Self::tests(declared, &query.conditions) else {
            return Ok(Vec::new());
        };
        // A sort by a field that is not queryable, or that is a list, keeps the kind's order.
        let sort = query.sort.as_ref().and_then(|(name, direction)| {
            queryable(declared, name)
                .filter(|(_, list)| !list)
                .map(|(number, _)| {
                    let [values, none] = sorted_tags(kind, number);
                    [(values, *direction), (none, Direction::Ascending)]
                })
        });
        let tags: Vec<Range> = tests
            .iter()
            .map(|(number, test)| test_range(kind, *number, test))
            .collect();
        let (by, window) = (ascending(moment), Window::new(offset, limit));
        let entries = match (sort, tests.as_slice()) {
            (Some(ranges), _) => self.lists.by_tag(&ranges, by, &tags, window),
            (None, []) => self.lists.listed(&all_range(kind), by, window),
            // The items with one value are found without looking at any other.
            (None, [(number, test @ (Test::Equals(_) | Test::Contains(_)))]) => {
                let range = (test_range(kind, *number, test), Direction::Ascending);
                self.lists.by_tag(&[range], by, &[], window)
            }
            (None, _) => self.lists.matching(by, &tags, window),
        };
        Self::ids(kind, entries)
    }

    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError> {
        self.lists
            .record(&record_key(Record::Address, key.as_str().as_bytes()))
            .and_then(|record| {
                record
                    .map(|record| decode_target(&record, &self.build.types))
                    .transpose()
            })
    }

    fn around(&self, moment: Timestamp, id: &ContentId) -> Result<Around, IndexError> {
        let kind = id.kind();
        let found = if self.dated(kind) {
            self.get(id)
        } else {
            Ok(None)
        };
        found.and_then(|found| {
            let Some(item) = found.filter(|item| item.visible_from.at(moment)) else {
                return Ok(Around::default());
            };
            let (place, _) = visible_entries(&item, &[]);
            let range = seen(all_range(kind), moment);
            let beside = |direction| {
                let entry = self.lists.beside(&range, &place, direction);
                let ids = Self::ids(kind, entry.map(|entry| entry.into_iter().collect()));
                ids.map(|ids| ids.into_iter().next())
            };
            beside(Direction::Ascending).and_then(|older| {
                beside(Direction::Descending).map(|newer| Around { older, newer })
            })
        })
    }

    fn between(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        from: Timestamp,
        until: Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let limit = if self.dated(kind) { limit } else { 0 };
        let range = between_range(kind, moment, from, until);
        self.listed(kind, &range, ascending(moment), Window::new(offset, limit))
    }

    fn by_author(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        // A hierarchical kind has no such list.
        let range = author_range(kind, author, moment);
        self.listed(kind, &range, ascending(moment), Window::new(offset, limit))
    }

    fn search(
        &self,
        moment: Timestamp,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError> {
        let kinds = search.kinds.iter();
        let asked = Asked {
            terms: search.terms,
            by: ascending(moment),
            kinds: kinds
                .filter_map(|kind| self.among(moment, *kind, search.among))
                .collect(),
            by_date: search.by_date,
            window: Window::new(offset, limit),
        };
        self.lists.search(&asked).and_then(|(found, total)| {
            let items: Result<Vec<_>, _> = found
                .iter()
                .map(|(entry, score)| {
                    let item = addressed_item(entry).and_then(|(folder, path)| {
                        let kind = self.build.types.kind_of(folder);
                        kind.zip(ContentPath::new(path).ok())
                    });
                    item.map(|(kind, path)| (ContentId::new(kind, path), *score))
                        .ok_or("an address without its item")
                        .map_err(damaged)
                })
                .collect();
            items.map(|items| Matches { items, total })
        })
    }

    fn states(&self) -> Result<BTreeMap<RecordName, RecordState>, IndexError> {
        let records = self.lists.records(&every(Record::State), usize::MAX);
        records.and_then(|records| {
            let types = &self.build.types;
            { records.iter().map(|record| decode_state(record, types)) }.collect()
        })
    }

    fn asked_for(&self, asked: &index::Asked) -> Result<BTreeSet<ContentId>, IndexError> {
        let window = Window::new(0, u64::MAX);
        let entries = self.lists.listed(&asked_range(asked), EVER, window);
        entries.and_then(|entries| {
            let types = &self.build.types;
            { entries.iter() }
                .map(|entry| asking_item(entry, asked, types))
                .collect()
        })
    }

    fn former(&self) -> Result<BTreeMap<Target, Vec<FormerAddress>>, IndexError> {
        let records = self.lists.records(&every(Record::Former), usize::MAX);
        records.and_then(|records| {
            let types = &self.build.types;
            { records.iter().map(|record| decode_former(record, types)) }.collect()
        })
    }

    fn pattern(&self, name: &PatternName) -> Result<Option<String>, IndexError> {
        let key = record_key(Record::Pattern, name.as_str().as_bytes());
        self.lists.record(&key).and_then(|record| {
            let body = record.map(|record| String::from_utf8(record.to_vec()).map_err(damaged));
            body.transpose()
        })
    }

    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError> {
        self.lists
            .record(&record_key(Record::Redirect, key.as_str().as_bytes()))
            .and_then(|record| {
                record
                    .map(|record| decode_redirect(&record, &self.build.types))
                    .transpose()
            })
    }

    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError> {
        let range = redirects_after(after.map(AddressKey::as_str));
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        self.lists.records(&range, limit).and_then(|records| {
            records
                .iter()
                .map(|record| decode_redirect(record, &self.build.types))
                .collect()
        })
    }
}
