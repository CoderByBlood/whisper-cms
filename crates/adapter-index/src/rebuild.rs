//! A rebuild: one write transaction that empties the index, writes it again, and commits it whole
//! (research R3). A failure inside the transaction, such as a full disk, is reported as damage:
//! nothing is committed, and the rebuild can be run again.

use std::collections::BTreeMap;

use application::index::{
    IndexBuild, IndexError, IndexRebuild, IndexedItem, IndexedTerm, decode_item, encode_build,
    encode_fields, encode_item, encode_redirect, encode_target, encode_term,
};
use domain::address::{Address, Target};
use domain::content::{ContentItem, ContentKind, ContentTypes, FieldValue, Fields, VisibleFrom};
use domain::redirect::StoredRedirect;
use redb::{ReadableTable, Table, WriteTransaction};

use crate::tables::{
    ADDRESSES, ARCHIVE, ARCHIVE_ROW, AUTHOR_ITEMS, BUILD, BUILD_KEY, BY_DATE, FIELD_VALUES, ITEMS,
    KIND_ORDER, REDIRECTS, SCHEDULE, SLUGS, STICKY, TERM_NUMBERS, TERMS, all_key, archive_entry,
    archive_key, author_key, damaged, date_key, field_key, field_row, item_key, order_key,
    order_value, schedule_key, slug_key, term_key,
};

/// A rebuild of a [`crate::RedbIndex`]. Dropping it without committing leaves the index as it
/// was.
pub struct RedbRebuild {
    transaction: WriteTransaction,
}

impl std::fmt::Debug for RedbRebuild {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedbRebuild")
            .finish_non_exhaustive()
    }
}

impl RedbRebuild {
    /// Empties every table of `transaction`, those of an older schema too, and creates the
    /// tables of this one, so that an index without items still has them all.
    pub(crate) fn new(transaction: WriteTransaction) -> Result<Self, IndexError> {
        // Failures inside a transaction cannot be caused by a test, so the steps are chained
        // rather than returned early, which would leave a region only a failure reaches.
        let emptied = transaction
            .list_tables()
            .map(Iterator::collect::<Vec<_>>)
            .map_err(damaged)
            .and_then(|tables| {
                tables.into_iter().try_for_each(|table| {
                    transaction.delete_table(table).map(drop).map_err(damaged)
                })
            });
        let created = emptied.and_then(|()| {
            transaction
                .open_table(BUILD)
                .map(drop)
                .and_then(|()| transaction.open_table(ITEMS).map(drop))
                .and_then(|()| transaction.open_table(SLUGS).map(drop))
                .and_then(|()| transaction.open_table(BY_DATE).map(drop))
                .and_then(|()| transaction.open_table(STICKY).map(drop))
                .and_then(|()| transaction.open_table(KIND_ORDER).map(drop))
                .and_then(|()| transaction.open_table(SCHEDULE).map(drop))
                .and_then(|()| transaction.open_table(TERMS).map(drop))
                .and_then(|()| transaction.open_table(TERM_NUMBERS).map(drop))
                .and_then(|()| transaction.open_table(ARCHIVE).map(drop))
                .and_then(|()| transaction.open_table(FIELD_VALUES).map(drop))
                .and_then(|()| transaction.open_table(ADDRESSES).map(drop))
                .and_then(|()| transaction.open_table(REDIRECTS).map(drop))
                .and_then(|()| transaction.open_table(AUTHOR_ITEMS).map(drop))
                .map_err(damaged)
        });
        created.map(|()| Self { transaction })
    }

    /// Numbers the terms put, in key order, into [`TERM_NUMBERS`], and gives the numbers by key.
    fn number_terms(&self) -> Result<BTreeMap<String, u32>, IndexError> {
        let transaction = &self.transaction;
        let keys: Result<Vec<String>, IndexError> = transaction
            .open_table(TERMS)
            .map_err(damaged)
            .and_then(|terms| {
                terms.iter().map_err(damaged).and_then(|entries| {
                    entries
                        .map(|entry| {
                            entry
                                .map(|(key, _)| key.value().to_owned())
                                .map_err(damaged)
                        })
                        .collect()
                })
            });
        let numbered = keys.map(|keys| {
            keys.into_iter()
                .zip(0_u32..)
                .collect::<BTreeMap<String, u32>>()
        });
        numbered.and_then(|numbers| {
            transaction
                .open_table(TERM_NUMBERS)
                .and_then(|mut table| {
                    numbers
                        .iter()
                        .try_for_each(|(key, number)| table.insert(key.as_str(), number).map(drop))
                        .map_err(redb::TableError::from)
                })
                .map_err(damaged)
                .map(|()| numbers)
        })
    }

    /// Writes the tables found from the items: slugs, children, dates, visibility, archives, and
    /// the rows of queryable fields.
    /// They are written at the commit, when the time zone of the dates and every term are known,
    /// so a later `put` of an item replaces everything an earlier one would have written.
    fn write_lookups(&self, build: &IndexBuild) -> Result<(), IndexError> {
        let numbers = self.number_terms();
        let transaction = &self.transaction;
        let tables = transaction
            .open_table(ITEMS)
            .and_then(|items| transaction.open_table(SLUGS).map(|slugs| (items, slugs)))
            .and_then(|(items, slugs)| {
                transaction
                    .open_table(BY_DATE)
                    .map(|dates| (items, slugs, dates))
            })
            .and_then(|(items, slugs, dates)| {
                transaction
                    .open_table(STICKY)
                    .map(|sticky| (items, slugs, dates, sticky))
            })
            .and_then(|(items, slugs, dates, sticky)| {
                transaction
                    .open_table(KIND_ORDER)
                    .map(|order| (items, slugs, dates, sticky, order))
            })
            .and_then(|(items, slugs, dates, sticky, order)| {
                transaction
                    .open_table(SCHEDULE)
                    .map(|schedule| (items, slugs, dates, sticky, order, schedule))
            })
            .and_then(|(items, slugs, dates, sticky, order, schedule)| {
                transaction
                    .open_table(ARCHIVE)
                    .map(|archive| (items, slugs, dates, sticky, order, schedule, archive))
            })
            .and_then(|(items, slugs, dates, sticky, order, schedule, archive)| {
                transaction.open_table(FIELD_VALUES).map(|values| {
                    (
                        items, slugs, dates, sticky, order, schedule, archive, values,
                    )
                })
            })
            .and_then(
                |(items, slugs, dates, sticky, order, schedule, archive, values)| {
                    transaction.open_table(AUTHOR_ITEMS).map(|authors| {
                        (
                            items,
                            Lookups {
                                slugs,
                                dates,
                                sticky,
                                order,
                                schedule,
                                archive,
                                values,
                                authors,
                                types: build.types.clone(),
                                numbers: BTreeMap::new(),
                                filed: Vec::new(),
                            },
                        )
                    })
                },
            )
            .map_err(damaged);
        let tables = numbers.and_then(|numbers| {
            tables.map(|(items, lookups)| (items, Lookups { numbers, ..lookups }))
        });
        tables.and_then(|(items, mut lookups)| {
            let read = items.iter().map_err(damaged).and_then(|mut entries| {
                entries.try_for_each(|entry| {
                    entry
                        .map_err(damaged)
                        .and_then(|(_, record)| {
                            decode_item(record.value(), &build.zone, &build.types)
                        })
                        .and_then(|indexed| lookups.insert(&indexed))
                })
            });
            read.and_then(|()| lookups.write_archives().map_err(damaged))
        })
    }
}

/// The lookup tables a rebuild writes at its commit.
struct Lookups<'a> {
    slugs: Table<'a, &'static str, &'static str>,
    dates: Table<'a, &'static [u8], &'static str>,
    sticky: Table<'a, &'static [u8], &'static [u8]>,
    order: Table<'a, &'static [u8], &'static [u8]>,
    schedule: Table<'a, &'static [u8], ()>,
    archive: Table<'a, &'static [u8], &'static [u8]>,
    values: Table<'a, &'static [u8], &'static [u8]>,
    authors: Table<'a, &'static [u8], ()>,
    /// The kinds of the build, with their fields.
    types: ContentTypes,
    /// Each term's number, by its key.
    numbers: BTreeMap<String, u32>,
    /// The items to write into the archives once all are known.
    filed: Vec<Filed>,
}

/// An item that some archive holds.
struct Filed {
    /// Its [`order_key`].
    order: Vec<u8>,
    kind: ContentKind,
    /// The numbers of the terms it holds with their ancestors, ascending.
    numbers: Vec<u32>,
    /// Its [`archive_entry`].
    entry: Vec<u8>,
}

impl Lookups<'_> {
    /// Writes the lookups of `indexed`.
    fn insert(&mut self, indexed: &IndexedItem) -> Result<(), IndexError> {
        let item = &indexed.item;
        let path = item.path().as_str();
        let (parent, dated) = match item {
            ContentItem::Post(_) => (None, true),
            ContentItem::Page(page) => (page.parent(), false),
        };
        let key = slug_key(item.kind(), parent, &item.details().slug);
        let inserted = self
            .slugs
            .insert(key.as_str(), path)
            .map(drop)
            .and_then(|()| {
                if dated {
                    self.dates.insert(date_key(item).as_slice(), path).map(drop)
                } else {
                    Ok(())
                }
            });
        inserted
            .and_then(|()| self.insert_visibility(indexed))
            .and_then(|()| self.insert_values(indexed))
            .map_err(damaged)
            .map(|()| self.file(indexed))
    }

    /// Writes the rows of `indexed` into [`FIELD_VALUES`], unless it is never visible: one for
    /// each value of each queryable field of its kind, its default included, each value of a
    /// list once; one for each such field it has no value of; and one in its kind's order. Each
    /// row holds its queryable fields.
    fn insert_values(&mut self, indexed: &IndexedItem) -> Result<(), redb::StorageError> {
        let visible = indexed.visible_from != VisibleFrom::Never;
        // Every item is of a kind of the build: `decode_item` refuses any other.
        let rows: Vec<(Vec<u8>, Vec<u8>)> = self
            .types
            .get(indexed.item.kind())
            .filter(|_| visible)
            .map_or_else(Vec::new, |declared| {
                let given = declared.complete(&indexed.item.details().fields);
                let fields: Fields = declared
                    .queryable()
                    .filter_map(|(_, field)| {
                        given
                            .get(field.name())
                            .map(|value| (field.name().clone(), value.clone()))
                    })
                    .collect();
                let row = field_row(indexed, &encode_fields(&fields));
                declared
                    .queryable()
                    .flat_map(|(number, field)| match fields.get(field.name()) {
                        Some(FieldValue::List(values)) => values
                            .iter()
                            .map(|value| field_key(number, Some(value), indexed))
                            .collect(),
                        value => vec![field_key(number, value, indexed)],
                    })
                    .chain([all_key(indexed)])
                    .map(|key| (key, row.clone()))
                    .collect()
            });
        rows.iter()
            .try_for_each(|(key, row)| self.values.insert(key.as_slice(), row.as_slice()).map(drop))
    }

    /// Keeps `indexed` for the archive of each term it holds and each ancestor of them that is a
    /// term, unless it holds none or is never visible.
    fn file(&mut self, indexed: &IndexedItem) {
        if indexed.terms.is_empty() || indexed.visible_from == VisibleFrom::Never {
            return;
        }
        let mut numbers: Vec<u32> = Vec::new();
        for term in &indexed.terms {
            // The key of a term's parent is its own without its last slug.
            let key = term_key(term);
            numbers.extend(
                std::iter::successors(Some(key.as_str()), |key| {
                    key.rsplit_once('/').map(|(parent, _)| parent)
                })
                .filter_map(|key| self.numbers.get(key)),
            );
        }
        numbers.sort_unstable();
        numbers.dedup();
        self.filed.push(Filed {
            order: order_key(indexed),
            kind: indexed.item.kind(),
            entry: archive_entry(indexed, &numbers),
            numbers,
        });
    }

    /// Writes the archive of each term: the items kept for it, each once, in their kind's order,
    /// [`ARCHIVE_ROW`] to a row.
    fn write_archives(&mut self) -> Result<(), redb::StorageError> {
        self.filed.sort_unstable_by(|a, b| a.order.cmp(&b.order));
        let mut archives: BTreeMap<(u32, ContentKind), Vec<&Filed>> = BTreeMap::new();
        for filed in &self.filed {
            for number in &filed.numbers {
                archives
                    .entry((*number, filed.kind))
                    .or_default()
                    .push(filed);
            }
        }
        archives
            .iter()
            .flat_map(|((number, _), items)| {
                items.chunks(ARCHIVE_ROW).filter_map(move |row| {
                    let key = row.last().map(|last| archive_key(*number, &last.order));
                    key.map(|key| (key, row))
                })
            })
            .try_for_each(|(key, row)| {
                let entries: Vec<&[u8]> = row.iter().map(|filed| filed.entry.as_slice()).collect();
                self.archive
                    .insert(key.as_slice(), entries.concat().as_slice())
                    .map(drop)
            })
    }

    /// Writes when `indexed` becomes visible: into its kind's order, or for a sticky dated item
    /// into [`STICKY`], and for a dated item into its author's items, unless it is never
    /// visible; and into the schedule, when it becomes visible at an instant.
    fn insert_visibility(&mut self, indexed: &IndexedItem) -> Result<(), redb::StorageError> {
        if indexed.visible_from == VisibleFrom::Never {
            return Ok(());
        }
        let (table, dated) = match &indexed.item {
            ContentItem::Post(post) if post.sticky() => (&mut self.sticky, true),
            ContentItem::Post(_) => (&mut self.order, true),
            ContentItem::Page(_) => (&mut self.order, false),
        };
        let listed = table
            .insert(
                order_key(indexed).as_slice(),
                order_value(indexed).as_slice(),
            )
            .map(drop)
            .and_then(|()| {
                if dated {
                    self.authors
                        .insert(author_key(indexed).as_slice(), ())
                        .map(drop)
                } else {
                    Ok(())
                }
            });
        listed.and_then(|()| {
            indexed.visible_from.instant().map_or(Ok(()), |instant| {
                self.schedule
                    .insert(schedule_key(instant, &indexed.item.id()).as_slice(), ())
                    .map(drop)
            })
        })
    }
}

impl IndexRebuild for RedbRebuild {
    fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError> {
        self.transaction
            .open_table(ITEMS)
            .map_err(damaged)
            .and_then(|mut items| {
                items
                    .insert(
                        item_key(&item.item.id()).as_slice(),
                        encode_item(item).as_slice(),
                    )
                    .map(drop)
                    .map_err(damaged)
            })
    }

    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError> {
        self.transaction
            .open_table(TERMS)
            .map_err(damaged)
            .and_then(|mut terms| {
                terms
                    .insert(
                        term_key(term.term.id()).as_str(),
                        encode_term(term).as_slice(),
                    )
                    .map(drop)
                    .map_err(damaged)
            })
    }

    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError> {
        self.transaction
            .open_table(ADDRESSES)
            .map_err(damaged)
            .and_then(|mut addresses| {
                addresses
                    .insert(address.key().as_str(), encode_target(target).as_slice())
                    .map(drop)
                    .map_err(damaged)
            })
    }

    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError> {
        self.transaction
            .open_table(REDIRECTS)
            .map_err(damaged)
            .and_then(|mut redirects| {
                redirects
                    .insert(
                        redirect.address().key().as_str(),
                        encode_redirect(redirect).as_slice(),
                    )
                    .map(drop)
                    .map_err(damaged)
            })
    }

    fn commit(self, build: &IndexBuild) -> Result<(), IndexError> {
        let written = self.write_lookups(build).and_then(|()| {
            self.transaction
                .open_table(BUILD)
                .map_err(damaged)
                .and_then(|mut table| {
                    table
                        .insert(BUILD_KEY, encode_build(build).as_slice())
                        .map(drop)
                        .map_err(damaged)
                })
        });
        written.and_then(|()| self.transaction.commit().map_err(damaged))
    }
}
