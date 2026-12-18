//! The content index's ports and the values they carry (contracts/library-api.md).

use std::path::PathBuf;

use domain::configuration::TimeZoneName;
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, Slug, Sticky, Taxonomies, TaxonomySlug, Term,
    TermId, VisibleFrom,
};
use domain::repository::CommitId;
use jiff::Timestamp;

/// The version of the index's layout and item encoding. An index of another version is rebuilt,
/// never migrated (research R9). Version 2 adds each item's `visible_from` and the tables of
/// specs/011-publishing-states research R4; version 3 adds terms (specs/012-taxonomies research
/// R5).
pub const INDEX_SCHEMA_VERSION: u32 = 3;

/// A post or page as the index holds it: the item, its Markdown body, byte for byte, and from when
/// visitors see it (specs/011-publishing-states data-model.md `IndexedItem`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexedItem {
    /// The item.
    pub item: ContentItem,
    /// The Markdown after the front matter.
    pub body: String,
    /// From when visitors see it: its own value for a post, and for a page also no earlier than
    /// every page above it.
    pub visible_from: VisibleFrom,
    /// The terms it has once its references are resolved and the default category applied:
    /// sorted, without repeats, each of a taxonomy that classifies its kind
    /// (specs/012-taxonomies data-model.md).
    pub terms: Vec<TermId>,
}

impl IndexedItem {
    /// `item` and `body`, visible from the item's own value, as a post or a top page is.
    ///
    /// ```
    /// # use application::index::IndexedItem;
    /// # use domain::content::VisibleFrom;
    /// # fn check(item: domain::content::ContentItem) {
    /// let indexed = IndexedItem::new(item.clone(), String::new());
    /// assert_eq!(indexed.visible_from, VisibleFrom::of(item.details()));
    /// # }
    /// ```
    #[must_use]
    pub fn new(item: ContentItem, body: String) -> Self {
        let visible_from = VisibleFrom::of(item.details());
        Self {
            item,
            body,
            visible_from,
            terms: Vec::new(),
        }
    }

    /// The same item with `terms`, sorted and without repeats.
    #[must_use]
    pub fn with_terms(self, mut terms: Vec<TermId>) -> Self {
        terms.sort();
        terms.dedup();
        Self { terms, ..self }
    }

    /// The same item, below a page visible from `parent`: visible only once both are.
    #[must_use]
    pub fn below(self, parent: VisibleFrom) -> Self {
        Self {
            visible_from: self.visible_from.later(parent),
            ..self
        }
    }
}

/// A term as the index holds it: the term, and how many posts and pages hold it or a term below
/// it, whatever their status (specs/012-taxonomies data-model.md `IndexedTerm`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexedTerm {
    /// The term.
    pub term: Term,
    /// The posts holding it or a descendant, each counted once.
    pub posts: u64,
    /// The pages holding it or a descendant, each counted once.
    pub pages: u64,
}

/// What an index was built from: its schema version, the commit, the site's time zone (which the
/// items' dates mean instants in), the taxonomies, and how many posts and pages it holds.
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
    /// The site's taxonomies and default category the items' terms were resolved with.
    pub taxonomies: Taxonomies,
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

    /// Adds `term`, replacing a term with the same identity. Order does not matter, before or
    /// after the items that hold it.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError>;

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

    /// At most `limit` identities of the posts whose `visible_from` is at or before `moment`, from
    /// position `offset`, newest first: by date descending, then by identity. `which` takes all of
    /// them, only the sticky ones, or only the others (specs/011-publishing-states research R3).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn visible_posts(
        &self,
        moment: Timestamp,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// The earliest instant `t` of an item, post or page, visible `From(t)` with `t` after
    /// `after`; `None` when no item becomes visible later.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError>;

    /// The terms of `taxonomy`, in path order: every parent before its children
    /// (specs/012-taxonomies research R6).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn terms(&self, taxonomy: &TaxonomySlug) -> Result<Vec<IndexedTerm>, IndexError>;

    /// The term `id`.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn term(&self, id: &TermId) -> Result<Option<IndexedTerm>, IndexError>;

    /// At most `limit` identities of the items of `kind` holding `term` or a term below it whose
    /// `visible_from` is at or before `moment`, each once, from position `offset`: posts newest
    /// first as [`ContentIndex::visible_posts`] orders them, pages by path. Empty for an unknown
    /// term.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn term_items(
        &self,
        moment: Timestamp,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// At most `limit` identities of the posts whose `visible_from` is at or before `moment` and
    /// that hold every one of `terms`, each counting the terms below it, from position `offset`,
    /// newest first as [`ContentIndex::visible_posts`] orders them. Empty when `terms` is empty or
    /// names an unknown term.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn filtered_posts(
        &self,
        moment: Timestamp,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;
}
