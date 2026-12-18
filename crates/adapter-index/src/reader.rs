//! A reader: one read transaction, which sees the index as it was committed when it began, while
//! later rebuilds commit (research R2).

use std::sync::Arc;

use application::index::{
    ContentIndex, IndexBuild, IndexError, IndexedItem, decode_build, decode_item,
};
use domain::content::{ContentId, ContentKind, ContentPath, Slug, Sticky};
use jiff::Timestamp;
use redb::{Database, ReadOnlyTable, ReadTransaction, ReadableTable, TableDefinition, TableError};

use crate::tables::{
    BUILD, BUILD_KEY, ITEMS, PAGE_SLUGS, PLAIN_POSTS, POST_SLUGS, POSTS_BY_DATE, SCHEDULE,
    STICKY_POSTS, children_end, children_start, damaged, item_key, page_slug_key, schedule_after,
    scheduled_instant, visible_at,
};

/// A table of posts by the instant they become visible, newest first.
type VisibleTable = TableDefinition<'static, &'static [u8], &'static str>;

/// One entry of a lookup table: its key and the path it names.
type Entry<'a, K> = (
    redb::AccessGuard<'a, K>,
    redb::AccessGuard<'a, &'static str>,
);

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

    /// The first `count` posts of `table` visible at `moment`, with their keys, newest first.
    fn visible(
        &self,
        table: VisibleTable,
        moment: Timestamp,
        count: usize,
    ) -> Result<Vec<(Vec<u8>, ContentId)>, IndexError> {
        let start = visible_at(moment);
        self.table(table).and_then(|posts| {
            posts
                .range(start.as_slice()..)
                .map_err(damaged)
                .and_then(|entries| {
                    entries
                        .take(count)
                        .map(|entry| {
                            entry.map_err(damaged).and_then(|(key, path)| {
                                ContentPath::new(path.value()).map_err(damaged).map(|path| {
                                    (
                                        key.value().to_vec(),
                                        ContentId::new(ContentKind::Post, path),
                                    )
                                })
                            })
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
                        .map(|record| decode_item(record.value(), &self.build.zone))
                        .transpose()
                })
        })
    }

    fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError> {
        self.table(POST_SLUGS).and_then(|slugs| {
            slugs.get(slug.as_str()).map_err(damaged).and_then(|path| {
                self.item_at(
                    ContentKind::Post,
                    path.as_ref().map(redb::AccessGuard::value),
                )
            })
        })
    }

    fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        let key = page_slug_key(parent, slug);
        self.table(PAGE_SLUGS).and_then(|slugs| {
            slugs.get(key.as_str()).map_err(damaged).and_then(|path| {
                self.item_at(
                    ContentKind::Page,
                    path.as_ref().map(redb::AccessGuard::value),
                )
            })
        })
    }

    fn posts_newest_first(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        self.table(POSTS_BY_DATE).and_then(|by_date| {
            by_date
                .iter()
                .map_err(damaged)
                .and_then(|entries| Self::ids(ContentKind::Post, entries.skip(skip).take(take)))
        })
    }

    fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError> {
        let (start, end) = (children_start(parent), children_end(parent));
        self.table(PAGE_SLUGS).and_then(|slugs| {
            slugs
                .range(start.as_str()..end.as_str())
                .map_err(damaged)
                .and_then(|entries| Self::ids(ContentKind::Page, entries))
        })
    }

    fn visible_posts(
        &self,
        moment: Timestamp,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        let tables: &[VisibleTable] = match which {
            Sticky::Any => &[STICKY_POSTS, PLAIN_POSTS],
            Sticky::Only => &[STICKY_POSTS],
            Sticky::Not => &[PLAIN_POSTS],
        };
        // Each table is in key order, so the first `skip + take` of the merged listing are among
        // the first `skip + take` of each table (research R4).
        tables
            .iter()
            .map(|table| self.visible(*table, moment, skip.saturating_add(take)))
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
