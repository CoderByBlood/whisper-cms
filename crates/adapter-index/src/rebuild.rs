//! A rebuild: one write transaction that empties the index, writes it again, and commits it whole
//! (research R3). A failure inside the transaction, such as a full disk, is reported as damage:
//! nothing is committed, and the rebuild can be run again.

use std::collections::{BTreeMap, BTreeSet};

use application::index::{
    IndexBuild, IndexError, IndexRebuild, IndexedItem, IndexedTerm, decode_item, encode_build,
    encode_item, encode_term,
};
use domain::content::{ContentItem, TermId, TermPath, VisibleFrom};
use redb::{ReadableTable, Table, WriteTransaction};

use crate::tables::{
    ARCHIVE, BUILD, BUILD_KEY, ITEMS, PAGE_SLUGS, PLAIN_POSTS, POST_SLUGS, POSTS_BY_DATE, SCHEDULE,
    STICKY_POSTS, TERM_NUMBERS, TERMS, archive_key, archive_value, damaged, date_key, item_key,
    page_slug_key, schedule_key, term_key, visible_key,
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
                .and_then(|()| transaction.open_table(POST_SLUGS).map(drop))
                .and_then(|()| transaction.open_table(PAGE_SLUGS).map(drop))
                .and_then(|()| transaction.open_table(POSTS_BY_DATE).map(drop))
                .and_then(|()| transaction.open_table(STICKY_POSTS).map(drop))
                .and_then(|()| transaction.open_table(PLAIN_POSTS).map(drop))
                .and_then(|()| transaction.open_table(SCHEDULE).map(drop))
                .and_then(|()| transaction.open_table(TERMS).map(drop))
                .and_then(|()| transaction.open_table(TERM_NUMBERS).map(drop))
                .and_then(|()| transaction.open_table(ARCHIVE).map(drop))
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

    /// Writes the tables found from the items: slugs, children, dates, visibility, and archives.
    /// They are written at the commit, when the time zone of the dates and every term are known,
    /// so a later `put` of an item replaces everything an earlier one would have written.
    fn write_lookups(&self, build: &IndexBuild) -> Result<(), IndexError> {
        let numbers = self.number_terms();
        let transaction = &self.transaction;
        let tables = transaction
            .open_table(ITEMS)
            .and_then(|items| {
                transaction
                    .open_table(POST_SLUGS)
                    .map(|posts| (items, posts))
            })
            .and_then(|(items, posts)| {
                transaction
                    .open_table(PAGE_SLUGS)
                    .map(|pages| (items, posts, pages))
            })
            .and_then(|(items, posts, pages)| {
                transaction
                    .open_table(POSTS_BY_DATE)
                    .map(|dates| (items, posts, pages, dates))
            })
            .and_then(|(items, posts, pages, dates)| {
                transaction
                    .open_table(STICKY_POSTS)
                    .map(|sticky| (items, posts, pages, dates, sticky))
            })
            .and_then(|(items, posts, pages, dates, sticky)| {
                transaction
                    .open_table(PLAIN_POSTS)
                    .map(|plain| (items, posts, pages, dates, sticky, plain))
            })
            .and_then(|(items, posts, pages, dates, sticky, plain)| {
                transaction
                    .open_table(SCHEDULE)
                    .map(|schedule| (items, posts, pages, dates, sticky, plain, schedule))
            })
            .and_then(|(items, posts, pages, dates, sticky, plain, schedule)| {
                transaction.open_table(ARCHIVE).map(|archive| {
                    (
                        items,
                        Lookups {
                            posts,
                            pages,
                            dates,
                            sticky,
                            plain,
                            schedule,
                            archive,
                            numbers: BTreeMap::new(),
                        },
                    )
                })
            })
            .map_err(damaged);
        let tables = numbers.and_then(|numbers| {
            tables.map(|(items, lookups)| (items, Lookups { numbers, ..lookups }))
        });
        tables.and_then(|(items, mut lookups)| {
            items.iter().map_err(damaged).and_then(|mut entries| {
                entries.try_for_each(|entry| {
                    entry
                        .map_err(damaged)
                        .and_then(|(_, record)| decode_item(record.value(), &build.zone))
                        .and_then(|indexed| lookups.insert(&indexed))
                })
            })
        })
    }
}

/// The lookup tables a rebuild writes at its commit.
struct Lookups<'a> {
    posts: Table<'a, &'static str, &'static str>,
    pages: Table<'a, &'static str, &'static str>,
    dates: Table<'a, &'static [u8], &'static str>,
    sticky: Table<'a, &'static [u8], &'static str>,
    plain: Table<'a, &'static [u8], &'static str>,
    schedule: Table<'a, &'static [u8], ()>,
    archive: Table<'a, &'static [u8], &'static [u8]>,
    /// Each term's number, by its key.
    numbers: BTreeMap<String, u32>,
}

impl Lookups<'_> {
    /// Writes the lookups of `indexed`.
    fn insert(&mut self, indexed: &IndexedItem) -> Result<(), IndexError> {
        let path = indexed.item.path().as_str();
        let inserted = match &indexed.item {
            ContentItem::Post(post) => self
                .posts
                .insert(post.details().slug.as_str(), path)
                .map(drop)
                .and_then(|()| {
                    self.dates
                        .insert(date_key(&indexed.item).as_slice(), path)
                        .map(drop)
                }),
            ContentItem::Page(page) => {
                let key = page_slug_key(page.parent(), &page.details().slug);
                self.pages.insert(key.as_str(), path).map(drop)
            }
        };
        inserted
            .and_then(|()| self.insert_visibility(indexed))
            .and_then(|()| self.insert_archive(indexed))
            .map_err(damaged)
    }

    /// Writes `indexed` into the archive of each term it holds and each ancestor of them that is a
    /// term, once each, unless it is never visible.
    fn insert_archive(&mut self, indexed: &IndexedItem) -> Result<(), redb::StorageError> {
        let numbers: BTreeSet<u32> = indexed
            .terms
            .iter()
            .flat_map(|term| {
                std::iter::successors(Some(term.path().clone()), TermPath::parent)
                    .map(|path| TermId::new(term.taxonomy().clone(), path))
            })
            .filter_map(|term| self.numbers.get(&term_key(&term)).copied())
            .collect();
        let numbers: Vec<u32> = if indexed.visible_from == VisibleFrom::Never {
            Vec::new()
        } else {
            numbers.into_iter().collect()
        };
        let value = archive_value(indexed, &numbers);
        numbers.iter().try_for_each(|number| {
            self.archive
                .insert(archive_key(*number, indexed).as_slice(), value.as_slice())
                .map(drop)
        })
    }

    /// Writes when `indexed` becomes visible: into the schedule, and for a post into the table of
    /// its sticky flag. An item visible always or never has no such instant.
    fn insert_visibility(&mut self, indexed: &IndexedItem) -> Result<(), redb::StorageError> {
        let Some(instant) = indexed.visible_from.instant() else {
            return Ok(());
        };
        let item = &indexed.item;
        let listed = match item {
            ContentItem::Post(post) => {
                let table = if post.sticky() {
                    &mut self.sticky
                } else {
                    &mut self.plain
                };
                let key = visible_key(instant, item.path());
                table.insert(key.as_slice(), item.path().as_str()).map(drop)
            }
            ContentItem::Page(_) => Ok(()),
        };
        listed.and_then(|()| {
            self.schedule
                .insert(schedule_key(instant, &item.id()).as_slice(), ())
                .map(drop)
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
