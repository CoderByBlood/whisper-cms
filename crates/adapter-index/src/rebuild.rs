//! A rebuild: one write transaction that empties the index, writes it again, and commits it whole
//! (research R3). A failure inside the transaction, such as a full disk, is reported as damage:
//! nothing is committed, and the rebuild can be run again.

use application::index::{
    IndexBuild, IndexError, IndexRebuild, IndexedItem, decode_item, encode_build, encode_item,
};
use domain::content::ContentItem;
use redb::{ReadableTable, Table, WriteTransaction};

use crate::tables::{
    BUILD, BUILD_KEY, ITEMS, PAGE_SLUGS, PLAIN_POSTS, POST_SLUGS, POSTS_BY_DATE, SCHEDULE,
    STICKY_POSTS, damaged, date_key, item_key, page_slug_key, schedule_key, visible_key,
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
                .map_err(damaged)
        });
        created.map(|()| Self { transaction })
    }

    /// Writes the tables found from the items: slugs, children, dates, and visibility. They are
    /// written at
    /// the commit, when the time zone of the dates is known, so a later `put` of an item replaces
    /// everything an earlier one would have written.
    fn write_lookups(&self, build: &IndexBuild) -> Result<(), IndexError> {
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
                transaction.open_table(SCHEDULE).map(|schedule| {
                    (
                        items,
                        Lookups {
                            posts,
                            pages,
                            dates,
                            sticky,
                            plain,
                            schedule,
                        },
                    )
                })
            })
            .map_err(damaged);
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
            .map_err(damaged)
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
