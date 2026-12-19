//! A reader: one read transaction, which sees the index as it was committed when it began, while
//! later rebuilds commit (research R2).

use std::sync::Arc;

use application::index::{
    ContentIndex, Direction, FieldQuery, IndexBuild, IndexError, IndexedItem, IndexedTerm, Test,
    decode_build, decode_fields, decode_item, decode_redirect, decode_target, decode_term, order,
};
use domain::address::{AddressKey, Target};
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentType, FieldName, Fields, Slug, Sticky,
    TaxonomySlug, TermId,
};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use jiff::Timestamp;
use redb::{Database, ReadOnlyTable, ReadTransaction, ReadableTable, TableDefinition, TableError};

use crate::tables::{
    ADDRESSES, ARCHIVE, AUTHOR_ITEMS, BUILD, BUILD_KEY, BY_DATE, FIELD_VALUES, ITEMS, KIND_ORDER,
    REDIRECTS, SCHEDULE, SLUGS, STICKY, TERM_NUMBERS, TERMS, all_range, archive_range, archived,
    author_range, between_range, children_end, children_start, damaged, field_range,
    field_row_parts, item_key, kind_range, order_path_start, order_start, schedule_after,
    scheduled_instant, slug_key, taxonomy_range, term_key, value_range,
};

/// A table of items in their kind's order, with the instant each becomes visible.
type OrderTable = TableDefinition<'static, &'static [u8], &'static [u8]>;

/// One entry of a lookup table: its key and the path it names.
type Entry<'a, K> = (
    redb::AccessGuard<'a, K>,
    redb::AccessGuard<'a, &'static str>,
);

/// One entry of [`FIELD_VALUES`].
type RowEntry<'a> = Result<
    (
        redb::AccessGuard<'a, &'static [u8]>,
        redb::AccessGuard<'a, &'static [u8]>,
    ),
    redb::StorageError,
>;

/// A row of [`FIELD_VALUES`] whose item is visible at the moment asked about: its identity and
/// its queryable fields.
struct Row {
    id: ContentId,
    fields: Fields,
}

/// The rows of `entry` visible at `moment`, of an item of `declared` in an index built as
/// `build`; `None` for an item hidden then.
fn row(
    entry: RowEntry<'_>,
    declared: &ContentType,
    moment: Timestamp,
    build: &IndexBuild,
) -> Option<Result<Row, IndexError>> {
    entry
        .map_err(damaged)
        .and_then(|(_, value)| {
            let (visible, fields, path) = field_row_parts(value.value(), moment);
            visible
                .then(|| {
                    decode_fields(fields, declared, &build.zone, &build.types).and_then(|fields| {
                        path_of(path, 0).map(|path| Row {
                            id: ContentId::new(declared.kind(), path),
                            fields,
                        })
                    })
                })
                .transpose()
        })
        .transpose()
}

/// At most `take` identities of `rows` after the first `skip`.
fn window_ids(
    rows: impl Iterator<Item = Result<Row, IndexError>>,
    skip: usize,
    take: usize,
) -> Result<Vec<ContentId>, IndexError> {
    rows.skip(skip)
        .take(take)
        .map(|row| row.map(|row| row.id))
        .collect()
}

/// The items of an iterator in descending order with each run of equal items, as `same` says,
/// turned back around: read from the end of a table, the greatest values come first and ties
/// keep the table's order (research R8). It reads no further than the run it gives.
struct Runs<I: Iterator, F> {
    items: std::iter::Peekable<I>,
    /// The rest of the current run, its first item last.
    run: Vec<I::Item>,
    same: F,
}

impl<I: Iterator, F: Fn(&I::Item, &I::Item) -> bool> Iterator for Runs<I, F> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        let Self { items, run, same } = self;
        if run.is_empty() {
            run.extend(items.next());
            while let Some(next) =
                items.next_if(|next| run.last().is_some_and(|last| same(last, next)))
            {
                run.push(next);
            }
        }
        run.pop()
    }
}

/// The index as it was committed when this reader began.
pub struct RedbReader {
    /// Kept open while the reader lives: a read transaction does not keep its database open.
    _database: Arc<Database>,
    transaction: ReadTransaction,
    build: IndexBuild,
}

impl std::fmt::Debug for RedbReader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedbReader")
            .field("build", &self.build)
            .finish_non_exhaustive()
    }
}

/// What a failure to open the build table means: a file that was never built has no index.
#[expect(
    clippy::obfuscated_if_else,
    reason = "branch-free, so the storage failures no test can cause leave no uncovered region"
)]
fn build_table_error(error: TableError) -> IndexError {
    let never_built = matches!(error, TableError::TableDoesNotExist(_));
    never_built
        .then_some(IndexError::Missing)
        .unwrap_or(damaged(error))
}

impl RedbReader {
    /// A reader of `transaction`, once its build record is found and of this schema.
    pub(crate) fn new(
        database: Arc<Database>,
        transaction: ReadTransaction,
    ) -> Result<Self, IndexError> {
        // A built index always has its build record: the rebuild writes it before it commits.
        let build = transaction
            .open_table(BUILD)
            .map_err(build_table_error)
            .and_then(|table| {
                table
                    .get(BUILD_KEY)
                    .map_err(damaged)
                    .and_then(|record| record.ok_or(IndexError::Missing))
                    .and_then(|record| decode_build(record.value()))
            });
        build.map(|build| Self {
            _database: database,
            transaction,
            build,
        })
    }

    fn table<K: redb::Key + 'static, V: redb::Value + 'static>(
        &self,
        definition: TableDefinition<K, V>,
    ) -> Result<ReadOnlyTable<K, V>, IndexError> {
        self.transaction.open_table(definition).map_err(damaged)
    }

    /// The item at `path` of `kind`, which a lookup table named.
    fn item_at(
        &self,
        kind: ContentKind,
        path: Option<&str>,
    ) -> Result<Option<IndexedItem>, IndexError> {
        // A lookup table holds only paths the rebuild wrote, so each is valid.
        path.map(|path| {
            ContentPath::new(path)
                .map_err(damaged)
                .and_then(|path| self.get(&ContentId::new(kind, path)))
        })
        .transpose()
        .map(Option::flatten)
    }

    /// Whether `kind` is one of the index's dated kinds.
    fn dated(&self, kind: ContentKind) -> bool {
        self.build.types.is_hierarchical(kind) == Some(false)
    }

    /// The first `count` items of a dated `kind` in `table` from key `start` to before `end`,
    /// with their keys, newest first.
    fn visible_in<V: redb::Value + 'static>(
        &self,
        table: TableDefinition<'static, &'static [u8], V>,
        kind: ContentKind,
        (start, end, path_start): (&[u8], &[u8], usize),
        count: usize,
    ) -> Result<Vec<(Vec<u8>, ContentId)>, IndexError> {
        // An empty range, as of instants after the moment, has its start after its end.
        let end = end.max(start);
        self.table(table).and_then(|items| {
            items
                .range(start..end)
                .map_err(damaged)
                .and_then(|entries| {
                    entries
                        .take(count)
                        .map(|entry| {
                            entry.map_err(damaged).and_then(|(key, _)| {
                                let key = key.value().to_vec();
                                path_of(&key, path_start)
                                    .map(|path| (key.clone(), ContentId::new(kind, path)))
                            })
                        })
                        .collect()
                })
        })
    }

    /// The items of the dated `kind` in `tables` from key `start` to before `end`, merged in key
    /// order, at most `take` after the first `skip`. Each table is in key order, so the first
    /// `skip + take` of the merged listing are among the first `skip + take` of each table
    /// (research R4).
    fn merged(
        &self,
        tables: &[OrderTable],
        kind: ContentKind,
        (start, end): &(Vec<u8>, Vec<u8>),
        (skip, take): (usize, usize),
    ) -> Result<Vec<ContentId>, IndexError> {
        let keys = (start.as_slice(), end.as_slice(), order_path_start(kind));
        tables
            .iter()
            .map(|table| self.visible_in(*table, kind, keys, skip.saturating_add(take)))
            .collect::<Result<Vec<_>, _>>()
            .map(|listings| {
                let mut merged: Vec<_> = listings.into_iter().flatten().collect();
                merged.sort();
                merged
                    .into_iter()
                    .skip(skip)
                    .take(take)
                    .map(|(_, id)| id)
                    .collect()
            })
    }

    /// The number of the term `id`, if the index has it.
    fn term_number(&self, id: &TermId) -> Result<Option<u32>, IndexError> {
        self.table(TERM_NUMBERS).and_then(|numbers| {
            numbers
                .get(term_key(id).as_str())
                .map(|number| number.map(|number| number.value()))
                .map_err(damaged)
        })
    }

    /// The items of `kind` in the archive of the term numbered `number` visible at `moment` that
    /// also hold every term numbered in `others`, in archive order, from position `offset`, at
    /// most `limit`.
    fn archive(
        &self,
        number: u32,
        kind: ContentKind,
        moment: Timestamp,
        others: &[u32],
        (offset, limit): (u64, u64),
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let dated = self.dated(kind);
        let (start, end) = archive_range(number, kind, dated, moment);
        self.table(ARCHIVE).and_then(|archive| {
            archive
                .range(start.as_slice()..end.as_slice())
                .map_err(damaged)
                .and_then(|rows| {
                    rows.flat_map(|row| {
                        let row = row.map_err(damaged);
                        // A failure no test can cause is passed on without a branch of its own.
                        let failed = row.as_ref().err().cloned().map(Err);
                        let paths: Vec<Result<Vec<u8>, IndexError>> = row
                            .iter()
                            .flat_map(|(_, row)| {
                                archived(row.value())
                                    .filter(|item| {
                                        item.visible(moment)
                                            && others.iter().all(|number| item.holds(*number))
                                    })
                                    .map(|item| Ok(item.path.to_vec()))
                                    .collect::<Vec<_>>()
                            })
                            .collect();
                        failed.into_iter().chain(paths)
                    })
                    .skip(skip)
                    .take(take)
                    .map(|path| {
                        path.and_then(|path| path_of(&path, 0))
                            .map(|path| ContentId::new(kind, path))
                    })
                    .collect()
                })
        })
    }

    /// The identities of the `kind` items at the paths `entries` gives.
    fn ids<'a, K: redb::Key + 'static>(
        kind: ContentKind,
        entries: impl Iterator<Item = Result<Entry<'a, K>, redb::StorageError>>,
    ) -> Result<Vec<ContentId>, IndexError> {
        entries
            .map(|entry| {
                entry
                    .map_err(damaged)
                    .and_then(|(_, path)| ContentPath::new(path.value()).map_err(damaged))
                    .map(|path| ContentId::new(kind, path))
            })
            .collect()
    }
}

impl ContentIndex for RedbReader {
    fn build(&self) -> &IndexBuild {
        &self.build
    }

    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.table(ITEMS).and_then(|items| {
            items
                .get(item_key(id).as_slice())
                .map_err(damaged)
                .and_then(|record| {
                    record
                        .map(|record| {
                            decode_item(record.value(), &self.build.zone, &self.build.types)
                        })
                        .transpose()
                })
        })
    }

    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        let key = slug_key(kind, parent, slug);
        self.table(SLUGS).and_then(|slugs| {
            slugs.get(key.as_str()).map_err(damaged).and_then(|path| {
                // A dated item's key has no parent, so it is found only without one.
                self.item_at(kind, path.as_ref().map(redb::AccessGuard::value))
            })
        })
    }

    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let (start, end) = kind_range(kind);
        self.table(BY_DATE).and_then(|by_date| {
            by_date
                .range(start.as_slice()..end.as_slice())
                .map_err(damaged)
                .and_then(|entries| Self::ids(kind, entries.skip(skip).take(take)))
        })
    }

    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
    ) -> Result<Vec<ContentId>, IndexError> {
        // A dated kind's slugs are keyed as if at its top, and are no one's children.
        let hierarchical = !self.dated(kind);
        let (start, end) = (children_start(kind, parent), children_end(kind, parent));
        self.table(SLUGS).and_then(|slugs| {
            slugs
                .range(start.as_str()..end.as_str())
                .map_err(damaged)
                .and_then(|entries| Self::ids(kind, entries.filter(|_| hierarchical)))
        })
    }

    fn visible(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let tables: &[OrderTable] = match (self.dated(kind), which) {
            (false, _) => &[],
            (true, Sticky::Any) => &[STICKY, KIND_ORDER],
            (true, Sticky::Only) => &[STICKY],
            (true, Sticky::Not) => &[KIND_ORDER],
        };
        let range = (order_start(kind, true, moment), kind_range(kind).1);
        self.merged(tables, kind, &range, (skip, take))
    }

    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError> {
        let (start, end) = taxonomy_range(taxonomy);
        self.table(TERMS).and_then(|terms| {
            terms
                .range(start.as_str()..end.as_str())
                .map_err(damaged)
                .and_then(|entries| {
                    entries
                        .map(|entry| {
                            entry
                                .map_err(damaged)
                                .and_then(|(_, record)| decode_term(record.value()))
                        })
                        .collect()
                })
        })
    }

    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError> {
        self.table(TERMS).and_then(|terms| {
            terms
                .get(term_key(id).as_str())
                .map_err(damaged)
                .and_then(|record| record.map(|record| decode_term(record.value())).transpose())
        })
    }

    fn term_items(
        &self,
        moment: Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.term_number(term).and_then(|number| {
            number.map_or(Ok(Vec::new()), |number| {
                self.archive(number, kind, moment, &[], (offset, limit))
            })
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
        // Each term's number and items of `kind`; none when one is unknown, none for no term,
        // and none for a hierarchical kind.
        let terms = if self.dated(kind) { terms } else { &[] };
        let found: Result<Option<Vec<(u64, u32)>>, IndexError> = terms
            .iter()
            .map(|term| {
                self.term(term).and_then(|record| {
                    self.term_number(term).map(|number| {
                        record
                            .zip(number)
                            .map(|(record, number)| (term_count(&record, kind), number))
                    })
                })
            })
            .collect();
        found.and_then(|found| {
            let mut found = found.unwrap_or_default();
            // The archive of the term with the fewest items is the shortest to scan.
            found.sort_unstable();
            let numbers: Vec<u32> = found.iter().map(|(_, number)| *number).collect();
            numbers
                .split_first()
                .map_or(Ok(Vec::new()), |(first, others)| {
                    self.archive(*first, kind, moment, others, (offset, limit))
                })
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
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let Some(declared) = self.build.types.get(kind) else {
            return Ok(Vec::new());
        };
        let number = |name: &FieldName| {
            declared
                .queryable()
                .find(|(_, field)| field.name() == name)
                .map(|(number, _)| number)
        };
        // One scan (research R8): the sort field's rows; else those of the first equality's
        // value; else every item's. A field that is not queryable has no rows: a condition on it
        // matches nothing, and a sort by it keeps the kind's order.
        let sort = query
            .sort
            .as_ref()
            .and_then(|(name, direction)| number(name).map(|number| (name, number, *direction)));
        let equality = query
            .conditions
            .iter()
            .find_map(|condition| match &condition.test {
                Test::Equals(value) | Test::Contains(value) => {
                    number(&condition.field).map(|number| value_range(kind, number, value))
                }
                Test::Between { .. } => None,
            });
        let matching = |row: &Result<Row, IndexError>| {
            row.as_ref().map_or(true, |row| query.matches(&row.fields))
        };
        self.table(FIELD_VALUES).and_then(|table| {
            let read = |entry| row(entry, declared, moment, &self.build);
            let range = |(start, end): (Vec<u8>, Vec<u8>)| {
                table
                    .range(start.as_slice()..end.as_slice())
                    .map_err(damaged)
            };
            match sort {
                Some((name, number, direction)) => {
                    range(field_range(kind, number, true)).and_then(|values| {
                        range(field_range(kind, number, false)).and_then(|none| {
                            let none = none.filter_map(read).filter(matching);
                            match direction {
                                Direction::Ascending => window_ids(
                                    values.filter_map(read).filter(matching).chain(none),
                                    skip,
                                    take,
                                ),
                                Direction::Descending => {
                                    let same = |a: &Result<Row, IndexError>,
                                                b: &Result<Row, IndexError>| {
                                        matches!((a, b), (Ok(a), Ok(b)) if a
                                            .fields
                                            .get(name)
                                            .zip(b.fields.get(name))
                                            .is_some_and(|(a, b)| order(a, b).is_eq()))
                                    };
                                    let runs = Runs {
                                        items: values
                                            .rev()
                                            .filter_map(read)
                                            .filter(matching)
                                            .peekable(),
                                        run: Vec::new(),
                                        same,
                                    };
                                    window_ids(runs.chain(none), skip, take)
                                }
                            }
                        })
                    })
                }
                None => range(equality.unwrap_or_else(|| all_range(kind))).and_then(|rows| {
                    window_ids(rows.filter_map(read).filter(matching), skip, take)
                }),
            }
        })
    }

    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError> {
        self.table(ADDRESSES).and_then(|addresses| {
            addresses
                .get(key.as_str())
                .map_err(damaged)
                .and_then(|record| {
                    record
                        .map(|record| decode_target(record.value(), &self.build.types))
                        .transpose()
                })
        })
    }

    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError> {
        self.table(REDIRECTS).and_then(|redirects| {
            redirects
                .get(key.as_str())
                .map_err(damaged)
                .and_then(|record| {
                    record
                        .map(|record| decode_redirect(record.value(), &self.build.types))
                        .transpose()
                })
        })
    }

    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError> {
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        // No key holds a NUL, so this is the first key after `after`.
        let start = after.map_or_default(|after| format!("{}\0", after.as_str()));
        self.table(REDIRECTS).and_then(|redirects| {
            redirects
                .range(&(start.as_str()..))
                .map_err(damaged)
                .and_then(|entries| {
                    entries
                        .take(take)
                        .map(|entry| {
                            entry.map_err(damaged).and_then(|(_, record)| {
                                decode_redirect(record.value(), &self.build.types)
                            })
                        })
                        .collect()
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
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let tables: &[OrderTable] = if self.dated(kind) {
            &[STICKY, KIND_ORDER]
        } else {
            &[]
        };
        let range = between_range(kind, moment, from, until);
        self.merged(tables, kind, &range, (skip, take))
    }

    fn by_author(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        // A hierarchical kind's items are never in the table.
        let (start, end, path_start) = author_range(kind, author, moment);
        self.visible_in(
            AUTHOR_ITEMS,
            kind,
            (&start, &end, path_start),
            skip.saturating_add(take),
        )
        .map(|items| items.into_iter().skip(skip).map(|(_, id)| id).collect())
    }

    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError> {
        let start = schedule_after(after);
        self.table(SCHEDULE).and_then(|schedule| {
            schedule
                .range(start.as_slice()..)
                .map_err(damaged)
                .and_then(|mut entries| entries.next().transpose().map_err(damaged))
                .and_then(|first| {
                    first
                        .map(|(key, _)| scheduled_instant(key.value()))
                        .transpose()
                })
        })
    }
}

/// The path in `key` from byte `start`: a key the rebuild wrote holds a valid one there.
fn path_of(key: &[u8], start: usize) -> Result<ContentPath, IndexError> {
    std::str::from_utf8(key.get(start..).unwrap_or_default())
        .map_err(damaged)
        .and_then(|path| ContentPath::new(path).map_err(damaged))
}

/// The number of items of the dated `kind` holding `term` or a term below it, which only orders
/// the archives `filtered` scans. Pages are never dated, so they share the posts' arm.
fn term_count(term: &IndexedTerm, kind: ContentKind) -> u64 {
    match kind {
        ContentKind::Post | ContentKind::Page => term.posts,
        ContentKind::Custom(slug) => term.custom.get(&slug).copied().unwrap_or_default(),
    }
}
