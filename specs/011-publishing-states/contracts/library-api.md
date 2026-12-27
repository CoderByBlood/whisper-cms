# Library API: Publishing States and Scheduling

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public contracts this feature adds or changes. The port methods are added to `FakeIndexStore` and
to the `index_store` conformance suite in `testkit`; `SiteIndex` passes the same suite. Types are
those of [data-model.md](../data-model.md).

## domain::content::visibility

```rust
/// From when visitors see an item: never, always, or from an instant on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisibleFrom { Always, From(Timestamp), Never }

impl VisibleFrom {
    /// An item's own value, from the status and date in its details, without its ancestors.
    pub fn of(details: &Details) -> Self;
    /// The later of the two: a page's value is its own, later than its parent's.
    pub fn later(self, other: Self) -> Self;
    /// Whether visitors see it at `moment`; `From(t)` from `t` on, that instant included.
    pub fn at(self, moment: Timestamp) -> bool;
    /// The instant of `From(t)`.
    pub fn instant(self) -> Option<Timestamp>;
}

/// Which posts a listing takes.
pub enum Sticky { Any, Only, Not }

impl Sticky {
    /// Whether a post whose sticky flag is `sticky` is taken.
    pub const fn takes(self, sticky: bool) -> bool;
}
```

## application::index — `ContentIndex` additions

```rust
pub trait ContentIndex {
    // … the queries of feature 10, unchanged …

    /// At most `limit` identities of the posts whose `visible_from` is at or before `moment`,
    /// from position `offset`, newest first: by date descending, then by identity. `which`
    /// takes all of them, only the sticky ones, or only the others.
    ///
    /// # Errors
    ///
    /// `Damaged`.
    fn visible_posts(
        &self,
        moment: Timestamp,
        which: Sticky,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError>;

    /// The earliest `From(t)` of any item, post or page, with `t` after `after`; `None` when no
    /// item becomes visible later.
    ///
    /// # Errors
    ///
    /// `Damaged`.
    fn next_change(&self, after: Timestamp) -> Result<Option<Timestamp>, IndexError>;
}
```

`IndexedItem` gains `pub visible_from: VisibleFrom`. `rebuild_index` works it out for every item
before putting it (research R1), and `encode_item` / `decode_item` carry it.

## application::visibility

```rust
/// What visitors see in one index snapshot at one moment (FR-004 – FR-010).
pub struct Visitors<'a, I> { /* index, moment */ }

impl<'a, I: ContentIndex> Visitors<'a, I> {
    pub const fn new(index: &'a I, moment: Timestamp) -> Self;
    pub const fn moment(&self) -> Timestamp;

    /// Visible sticky posts newest first, then the other visible posts newest first.
    pub fn latest_posts(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
    /// Visible posts newest first, sticky or not.
    pub fn posts(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError>;
    /// The visible post with this slug; a hidden post is answered as a missing one.
    pub fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError>;
    /// The visible page under `parent` with this slug; a hidden page is answered as missing.
    pub fn page_by_slug(&self, parent: Option<&ContentPath>, slug: &Slug)
        -> Result<Option<IndexedItem>, IndexError>;
    /// The visible pages under `parent`, by slug.
    pub fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError>;
    /// The next instant after the moment at which an item becomes visible.
    pub fn next_change(&self) -> Result<Option<Timestamp>, IndexError>;
}

/// Every item of the index with its status and whether visitors see it at `moment`, after
/// checking that the index was built from `checked_out` with the time zone `zone`. Runs in the
/// span `whisper.content.list`.
///
/// # Errors
///
/// `ListError::OtherCommit`, `ListError::OtherTimeZone`, and `ListError::Index`.
pub fn list_content<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    zone: &TimeZoneName,
    moment: Timestamp,
) -> Result<ContentListing, ListError>;
```

## testkit

- `FakeIndexStore`: the two methods, by filtering and sorting every item (the reference).
- `conformance::index_store`: for generated items and moments, the two methods agree with the
  reference computed from `get`; listings page without repeats or gaps; a `Never` item is in no
  listing and no `next_change`.
- `content::sample_indexed_items`: gains an item of every status, sticky posts, scheduled posts and
  pages, and a page under a draft page.
