//! The content index's ports and the values they carry (contracts/library-api.md).

use std::path::PathBuf;

use domain::configuration::TimeZoneName;
use domain::content::{ContentId, ContentItem, ContentPath, Slug};
use domain::repository::CommitId;

/// The version of the index's layout and item encoding. An index of another version is rebuilt,
/// never migrated (research R9).
pub const INDEX_SCHEMA_VERSION: u32 = 1;

/// A post or page as the index holds it: the item and its Markdown body, byte for byte.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexedItem {
    /// The item.
    pub item: ContentItem,
    /// The Markdown after the front matter.
    pub body: String,
}

/// What an index was built from: its schema version, the commit, the site's time zone (which the
/// items' dates mean instants in), and how many posts and pages it holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexBuild {
    /// [`INDEX_SCHEMA_VERSION`] when it was written.
    pub schema_version: u32,
    /// The commit the content was read from.
    pub commit: CommitId,
    /// The site's time zone.
    pub zone: TimeZoneName,
    /// The number of posts.
    pub posts: u64,
    /// The number of pages.
    pub pages: u64,
}

/// Why the index cannot be read or written (data-model.md `index::IndexError`).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IndexError {
    /// There is no index yet.
    #[error("there is no content index yet; run `whisper rebuild-index`")]
    Missing,
    /// The index was built with another schema version.
    #[error(
        "the content index has schema version {found}, and this release reads version \
         {INDEX_SCHEMA_VERSION}; run `whisper rebuild-index`"
    )]
    Stale {
        /// The version found.
        found: u32,
    },
    /// The index cannot be read or decoded.
    #[error("the content index is damaged ({reason}); run `whisper rebuild-index`")]
    Damaged {
        /// What is wrong.
        reason: String,
    },
    /// Another process has the index open.
    #[error("the content index is in use by another WhisperCMS process; wait for it to finish")]
    InUse,
    /// The index's folder or file cannot be created or written.
    #[error("the content index at {} cannot be written: {reason}", path.display())]
    Unwritable {
        /// The folder or file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

/// The content index of one site: a derived store, rebuilt from Git (Principle IV).
pub trait IndexStore {
    /// Read access to a built index.
    type Index: ContentIndex;
    /// One rebuild in progress.
    type Rebuild: IndexRebuild;

    /// Opens the index for reading. A reader keeps the snapshot it opened while a rebuild in the
    /// same process runs, and sees the new index once it is opened again after the commit.
    ///
    /// # Errors
    ///
    /// [`IndexError::Missing`], [`IndexError::Stale`], [`IndexError::Damaged`], and
    /// [`IndexError::InUse`].
    fn open(&self) -> Result<Self::Index, IndexError>;

    /// Starts replacing the whole index. Until [`IndexRebuild::commit`], the previous index is
    /// unchanged and readable; dropping the rebuild without committing leaves it unchanged. A
    /// damaged or stale index, or none, is replaced as well.
    ///
    /// # Errors
    ///
    /// [`IndexError::InUse`] when another process has the index open or another rebuild is
    /// running, and [`IndexError::Unwritable`] when its folder or file cannot be created.
    fn rebuild(&self) -> Result<Self::Rebuild, IndexError>;
}

/// A rebuild in progress: everything put becomes the index at [`Self::commit`], and nothing else.
pub trait IndexRebuild {
    /// Adds `item`, replacing an item with the same identity. Order does not matter.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError>;

    /// Makes the items put so far, with `build`, the whole index, atomically and durably.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`]; the previous index is then unchanged.
    fn commit(self, build: &IndexBuild) -> Result<(), IndexError>;
}

/// The queries of the index on one snapshot of it (FR-007). Any query may fail with
/// [`IndexError::Damaged`] when a record cannot be decoded.
pub trait ContentIndex {
    /// The build record.
    fn build(&self) -> &IndexBuild;

    /// The item with identity `id`.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn get(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError>;

    /// The post whose slug is `slug`.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError>;

    /// The page under `parent` (`None`: a top page) whose slug is `slug`.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError>;

    /// At most `limit` post identities from position `offset`, newest first: by date descending,
    /// then by identity; posts without a date last, by identity.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn posts_newest_first(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;

    /// The identities of the pages whose parent is `parent` (`None`: top pages), by slug.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError>;
}
