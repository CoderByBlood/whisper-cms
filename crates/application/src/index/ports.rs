//! The content index's ports and the values they carry (contracts/library-api.md).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use domain::address::{Address, AddressKey, Addresses, Permalinks, Segment, Target};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::PatternName;
use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentTypes, Slug, Sticky, Taxonomies,
    TaxonomySlug, Term, TermId, TypeSlug, VisibleFrom,
};
use domain::html::RenderedContent;
use domain::media::{LibraryName, LocalFacts};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use domain::repository::{CommitId, RepositoryPath};
use domain::search::{ItemWords, Language};
use jiff::Timestamp;

use super::states::{Asked, RecordName, RecordState};
use super::{FieldQuery, Matches, Search};

/// The version of the index's layout and item encoding. An index of another version is rebuilt,
/// never migrated (research R9). Version 2 adds each item's `visible_from` and the tables of
/// specs/011-publishing-states research R4; version 3 adds terms (specs/012-taxonomies research
/// R5); version 4 keys every table by kind name and adds custom kinds and fields
/// (specs/013-custom-content-types research R8, R11); version 5 adds addresses
/// (specs/014-permalinks-url-resolution research R4, R8); version 6 keeps many items of a term's
/// archive in one row (docs/arc42 AD-053); version 7 adds redirects (specs/015-redirects research
/// R7); version 8 adds the digest of what the index holds (specs/018-server-runtime research R5);
/// version 10 is an index of `tantivy` (specs/030-site-search research R15); version 11 keeps the
/// segment of feeds in its build record (specs/031-feeds research R3); version 12 sorts by a field by
/// the tags of its values, without lists of their own (docs/arc42 AD-055); version 15 keeps the media of items, with
/// what is known of the files among them (specs/037-media-references research R10); version 16 can have the
/// sitemap beside the content (specs/038-sitemaps-discovery research R1); version 17 keeps the state of each record
/// and the former addresses, and has no sitemap (specs/039-live-content-updates research R3, R4, R6); version 18 says who could be an author
/// (specs/040-blue-green-swaps research R4); version 19 also has each item without its body (docs/arc42 AD-160);
/// version 20 says which WhisperCMS built it (specs/089-page-feed-repairs research R9).
pub const INDEX_SCHEMA_VERSION: u32 = 20;

/// The version of this WhisperCMS. An index that another one built is built again, as each may read or clean content
/// in another way (specs/089-page-feed-repairs research R9).
pub const PROGRAM: &str = env!("CARGO_PKG_VERSION");

/// The final HTML of an item, as a rebuild made it: with links to all items that visitors see at some
/// moment (specs/030-site-search research R17).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredContent {
    /// The HTML, which has been through the sanitizer, and the outline.
    pub content: RenderedContent,
    /// The moment from which it is right: the latest at which an item that it links to appears.
    /// `None`: always. Before it, the item's body has to be rendered.
    pub from: Option<Timestamp>,
}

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
    /// Its canonical address, if its kind's structure gives it one
    /// (specs/014-permalinks-url-resolution data-model.md).
    pub address: Option<Address>,
    /// What is known of the files in `media/` that it and its body reference, by their paths, each once
    /// (specs/037-media-references research R10).
    pub media: Vec<LocalFacts>,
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
            address: None,
            media: Vec::new(),
        }
    }

    /// What is known of the file `path`, from the top of the repository.
    #[must_use]
    pub fn facts(&self, path: &RepositoryPath) -> Option<&LocalFacts> {
        let at = self.media.binary_search_by(|facts| facts.path.cmp(path));
        at.ok().and_then(|at| self.media.get(at))
    }

    /// The same item with its canonical `address`.
    #[must_use]
    pub fn with_address(self, address: Option<Address>) -> Self {
        Self { address, ..self }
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

/// A term as the index holds it: the term, and how many items of each kind hold it or a term
/// below it, whatever their status (specs/012-taxonomies data-model.md `IndexedTerm`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexedTerm {
    /// The term.
    pub term: Term,
    /// The posts holding it or a descendant, each counted once.
    pub posts: u64,
    /// The pages holding it or a descendant, each counted once.
    pub pages: u64,
    /// The items of each declared kind holding it or a descendant, each counted once; kinds
    /// with none are left out (specs/013-custom-content-types data-model.md).
    pub custom: BTreeMap<TypeSlug, u64>,
    /// The address of its archive (specs/014-permalinks-url-resolution data-model.md).
    pub address: Address,
}

/// How many components and patterns in the content of a site visitors do not get
/// (specs/036-content-components research R6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UsesNotShown {
    /// The mistakes in uses, in items and in patterns.
    pub mistakes: u64,
    /// The uses of components that no plugin of the site has, in items and in patterns.
    pub missing: u64,
}

/// An address that an item, a term, or a listing left (specs/039-live-content-updates research R4).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormerAddress {
    /// The address, from the top of the host.
    pub address: Address,
    /// The place in the branch's own line of the commit that it left it with.
    pub place: u64,
    /// That commit.
    pub since: CommitId,
}

/// What an index was built from: its schema version, the commit, the site's time zone (which the
/// items' addresses and archives show dates in), the taxonomies and content types, and how many items of each
/// kind it holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IndexBuild {
    /// [`INDEX_SCHEMA_VERSION`] when it was written.
    pub schema_version: u32,
    /// The version of the WhisperCMS that wrote it: [`PROGRAM`], if it was this one.
    pub program: String,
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
    /// The site's content types the items were checked with (specs/013-custom-content-types
    /// research R3).
    pub types: ContentTypes,
    /// The number of items of each declared kind that has any.
    pub custom: BTreeMap<TypeSlug, u64>,
    /// The site's permalink settings the addresses were computed with; the bases of types and
    /// taxonomies are in `types` and `taxonomies` (specs/014-permalinks-url-resolution research
    /// R8).
    pub permalinks: Permalinks,
    /// The language whose rules the words of the items were read with, if the site names one
    /// (specs/030-site-search data-model.md).
    pub language: Option<Language>,
    /// The digest of the site's redirect settings and the path of its base address
    /// (`Redirects::digest`; specs/015-redirects research R7).
    pub redirects: Fingerprint,
    /// The digest of the HTML that the site permits (`PermittedHtml::digest`), with which the stored
    /// content was made (specs/030-site-search research R17).
    pub html: Fingerprint,
    /// The digest of the components in force (`Components::digest`), with which the stored content was made
    /// (specs/036-content-components research R9).
    pub components: Fingerprint,
    /// The digest of the sources of media (`Library::digest`), with which the stored content was made
    /// (specs/037-media-references research R10).
    pub library: Fingerprint,
    /// The digest of the names that could be authors, with which the items were checked
    /// (specs/040-blue-green-swaps research R4).
    pub authors: Fingerprint,
    /// In how many files of the content each source of media is used, whether it can be used or not.
    pub from_library: BTreeMap<LibraryName, u64>,
    /// What visitors do not get of the components and patterns.
    pub not_shown: UsesNotShown,
    /// The words before the number of a page that earlier commits used, the last one first,
    /// without the present one (specs/015-redirects research R3).
    pub former_page_bases: Vec<Segment>,
    /// How many commits the line of `commit` has, that included; 0 if its history was not read
    /// (specs/039-live-content-updates research R4).
    pub line: u64,
    /// The digest of every item, its content, term, address, and redirect stored, in the order they were put,
    /// and of `former_page_bases`: equal builds of one commit on any platform have the same
    /// (specs/018-server-runtime research R5).
    pub digest: Fingerprint,
}

impl IndexBuild {
    /// The addresses of the indexed site: of its items, archives, listings, and numbered pages.
    #[must_use]
    pub const fn addresses(&self) -> Addresses<'_> {
        Addresses::new(&self.permalinks, &self.types, &self.taxonomies, &self.zone)
    }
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
    /// Something else is writing the index, or the sitemap beside it, in this process or another.
    #[error(
        "another WhisperCMS process is writing the content index or the sitemap; wait for it to finish"
    )]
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
    /// One update in progress.
    type Update: IndexUpdate;

    /// Opens the index for reading: the last committed state, whole, also while another process has
    /// it open or rebuilds it. A reader keeps the state it opened, through any number of rebuilds; the
    /// new one is seen once the index is opened again after the commit.
    ///
    /// # Errors
    ///
    /// [`IndexError::Missing`], [`IndexError::Stale`], and [`IndexError::Damaged`].
    fn open(&self) -> Result<Self::Index, IndexError>;

    /// Starts replacing the whole index with items of kinds in `types`, which are those of the build
    /// that is committed. Readers never prevent it. Until [`IndexRebuild::commit`], the previous index is
    /// unchanged and readable; dropping the rebuild without committing leaves it unchanged. A
    /// damaged or stale index, or none, is replaced as well.
    ///
    /// # Errors
    ///
    /// [`IndexError::InUse`] while another rebuild is running, in this process or another, and
    /// [`IndexError::Unwritable`] when its folder or file cannot be created.
    fn rebuild(&self, types: &ContentTypes) -> Result<Self::Rebuild, IndexError>;

    /// Starts to change single records of the committed index, whose kinds are `types`. Until
    /// [`IndexRebuild::commit`], the index is unchanged and readable; dropping the update leaves it unchanged
    /// (specs/039-live-content-updates research R1, R5).
    ///
    /// # Errors
    ///
    /// Those of [`Self::open`], [`IndexError::InUse`] while something else writes, in this process or another,
    /// and [`IndexError::Unwritable`].
    fn update(&self, types: &ContentTypes) -> Result<Self::Update, IndexError>;

    /// Puts what updates left in pieces together, and removes the files that nobody needs. What readers find
    /// stays the same. Without an index there is nothing to do.
    ///
    /// # Errors
    ///
    /// [`IndexError::InUse`] and [`IndexError::Unwritable`]; the index is then as it was.
    fn tidy(&self) -> Result<(), IndexError>;
}

/// A rebuild in progress: everything put becomes the index at [`Self::commit`], and nothing else.
pub trait IndexRebuild {
    /// Adds `item`, replacing an item with the same identity, with the `words` by which it is found;
    /// `None` on a site that has no search. Order does not matter.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put(&mut self, item: &IndexedItem, words: Option<&ItemWords>) -> Result<(), IndexError>;

    /// Adds the final HTML of the item `id`, replacing what was added for it. Order does not matter,
    /// before or after the item (specs/030-site-search research R17).
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_content(&mut self, id: &ContentId, content: &StoredContent) -> Result<(), IndexError>;

    /// Adds the body of the pattern `name`, replacing what was added for it. Order does not matter
    /// (specs/036-content-components research R7).
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_pattern(&mut self, name: &PatternName, body: &str) -> Result<(), IndexError>;

    /// Adds `term`, replacing a term with the same identity. Order does not matter, before or
    /// after the items that hold it.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_term(&mut self, term: &IndexedTerm) -> Result<(), IndexError>;

    /// Stores that `address` names `target`, by the address's key, replacing what the key named
    /// (specs/014-permalinks-url-resolution research R4). Order does not matter.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_address(&mut self, address: &Address, target: &Target) -> Result<(), IndexError>;

    /// Adds `redirect`, replacing the redirects from the same address, by its key
    /// (specs/015-redirects research R7). Order does not matter.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_redirect(&mut self, redirect: &StoredRedirect) -> Result<(), IndexError>;

    /// Adds the `state` of the record `name`, replacing what was added for it. Order does not matter, before or
    /// after the record (specs/039-live-content-updates research R3).
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_state(&mut self, name: &RecordName, state: &RecordState) -> Result<(), IndexError>;

    /// Adds what the text of the item `id` `asked` for, replacing what was added for it. Order does not matter
    /// (specs/039-live-content-updates research R2).
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_asked(&mut self, id: &ContentId, asked: &BTreeSet<Asked>) -> Result<(), IndexError>;

    /// Adds the addresses that `target` had before, replacing what was added for it. Order does not matter
    /// (specs/039-live-content-updates research R4).
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn put_former(&mut self, target: &Target, former: &[FormerAddress]) -> Result<(), IndexError>;

    /// Makes the records put so far, with `build`, the whole index, atomically and durably; for an update, with
    /// all records that it neither put nor removed.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`]; the previous index is then unchanged.
    fn commit(self, build: &IndexBuild) -> Result<(), IndexError>;
}

/// An update in progress: what is put replaces the record of the same name, and all other records stay.
pub trait IndexUpdate: IndexRebuild {
    /// Removes the record `name` with its state: an item with its final HTML, its words, and what it asked for. A record that is not
    /// there is no error. What is put for it afterwards stays.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`] and [`IndexError::Damaged`].
    fn remove(&mut self, name: &RecordName) -> Result<(), IndexError>;
}

/// The items just before and after one, in the order of their kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// The next one in the list, which visitors have seen for longer.
    pub older: Option<ContentId>,
    /// The one before it in the list.
    pub newer: Option<ContentId>,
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

    /// The item with identity `id` as [`get`](Self::get) gives it, but with an empty body. Who reads many items and
    /// no body asks for this: bodies are most of an index.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError>;

    /// The final HTML of the item `id`, also of one that visitors do not see: whoever shows it asks
    /// for that first. `None` for an item that the index does not have, and for one that was added
    /// without it.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn content(&self, id: &ContentId) -> Result<Option<StoredContent>, IndexError>;

    /// The body of the pattern `name`, as written; `None` if the site has none of this name.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn pattern(&self, name: &PatternName) -> Result<Option<String>, IndexError>;

    /// The states of all records, as [`IndexRebuild::put_state`] stored them.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn states(&self) -> Result<BTreeMap<RecordName, RecordState>, IndexError>;

    /// The items whose texts asked for `asked`, as [`IndexRebuild::put_asked`] stored it.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn asked_for(&self, asked: &Asked) -> Result<BTreeSet<ContentId>, IndexError>;

    /// The former addresses of everything that has any, as [`IndexRebuild::put_former`] stored them.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn former(&self) -> Result<BTreeMap<Target, Vec<FormerAddress>>, IndexError>;

    /// The item of `kind` whose slug is `slug`: for a hierarchical kind, among the items under
    /// `parent` (`None`: the top ones); a dated kind's items have no parent, and `parent` must be
    /// `None` to find one (specs/013-custom-content-types research R9).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError>;

    /// At most `limit` identities of the items of a dated `kind` from position `offset`, newest
    /// first: by date descending, then by identity; items without a date last, by identity. Empty
    /// for a hierarchical kind.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn newest_first(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// The identities of the items of a hierarchical `kind` whose parent is `parent` (`None`: the
    /// top ones), by slug: all of them, or with a moment `at`, those whose `visible_from` is at or before it.
    /// Empty for a dated kind.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        at: Option<Timestamp>,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// At most `limit` identities of the items of a dated `kind` whose `visible_from` is at or
    /// before `moment`, from position `offset`, newest first: by date descending, then by
    /// identity. `which` takes all of them, only the sticky ones, or only the others
    /// (specs/011-publishing-states research R3). Empty for a hierarchical kind.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn visible(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// How many items [`visible`](Self::visible) lists at `moment` for `kind`, sticky or not, without having them
    /// all in memory.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn visible_count(&self, moment: Timestamp, kind: ContentKind) -> Result<u64, IndexError>;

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
    /// `visible_from` is at or before `moment`, each once, from position `offset`: a dated kind's
    /// newest first as [`ContentIndex::visible`] orders them, a hierarchical kind's by path. Empty
    /// for an unknown term.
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

    /// At most `limit` identities of the items of a dated `kind` whose `visible_from` is at or
    /// before `moment` and that hold every one of `terms`, each counting the terms below it, from
    /// position `offset`, newest first as [`ContentIndex::visible`] orders them. Empty when
    /// `terms` is empty or names an unknown term, and for a hierarchical kind.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn filtered(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// At most `limit` identities of the items of `kind` visible at `moment` that meet every
    /// condition of `query`, from position `offset` (specs/013-custom-content-types research
    /// R8): each item once, with its kind's defaults applied to its fields, as
    /// [`FieldQuery::matches`] says; sorted as [`FieldQuery::compare`] says, ties and an unsorted
    /// query in the kind's order: a dated kind's newest first by `visible_from`, then by path,
    /// and a hierarchical kind's by path. `query` is checked ([`FieldQuery::check`]) first; a
    /// condition the index cannot meet matches nothing, and an undeclared kind has no items.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn query(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// What the address of key `key` names: an item, a term's archive, or a listing, as
    /// [`IndexRebuild::put_address`] stored it (specs/014-permalinks-url-resolution research R4).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn by_address(&self, key: &AddressKey) -> Result<Option<Target>, IndexError>;

    /// The items just before and after `id` among those of its kind visible at `moment`, in the order
    /// that [`ContentIndex::visible`] gives them with [`Sticky::Any`]: whether an item is sticky makes
    /// no difference. None for an item that is not visible or not there, and for a hierarchical kind,
    /// which has no such order (specs/032-default-theme/contracts/library-api.md).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn around(&self, moment: Timestamp, id: &ContentId) -> Result<Around, IndexError>;

    /// At most `limit` identities of the items of a dated `kind` visible at `moment` whose
    /// `visible_from` is in `[from, until)`, from position `offset`, newest first as
    /// [`ContentIndex::visible`] orders them. Empty for a hierarchical kind (research R6).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn between(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        from: Timestamp,
        until: Timestamp,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// At most `limit` identities of the items of a dated `kind` by `author` visible at `moment`,
    /// from position `offset`, newest first as [`ContentIndex::visible`] orders them. Empty for a
    /// hierarchical kind (research R6).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn by_author(
        &self,
        moment: Timestamp,
        kind: ContentKind,
        author: &IdentityName,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// At most `limit` of the items visible at `moment` that `search` finds, from position `offset`,
    /// and how many it finds in all (specs/030-site-search research R8, R9). An item is found if it
    /// has everything that is sought and nothing that is left out:
    ///
    /// - a word is found as it is, and as every word of one of its stems. Its stems are those of the
    ///   search, and those that it has in visible items, where it may be written with accents;
    /// - a phrase is found where its words follow each other in one place of an item.
    ///
    /// `domain::search::Scale` says how well an item matches, with the numbers of all items visible at
    /// `moment`, whatever their kind; `domain::search::Standing` says their order, by the item's own
    /// date, then its address, those without one first, then its identity. Items that are not visible
    /// at `moment` never change anything. A search that seeks nothing finds nothing, as does one of an
    /// index without words.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn search(
        &self,
        moment: Timestamp,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError>;

    /// The redirects from the address of key `key`, as [`IndexRebuild::put_redirect`] stored them
    /// (specs/015-redirects research R7).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn redirect(&self, key: &AddressKey) -> Result<Option<StoredRedirect>, IndexError>;

    /// At most `limit` of the stored redirects whose address's key comes after `after` (`None`:
    /// all), in the order of their keys.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    fn redirects(
        &self,
        after: Option<&AddressKey>,
        limit: u64,
    ) -> Result<Vec<StoredRedirect>, IndexError>;
}
