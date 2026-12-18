//! What visitors see: the items of one index snapshot at one moment (specs/011-publishing-states
//! research R5). A hidden item is answered exactly as a missing one, so no answer tells a visitor
//! that an unpublished item exists (FR-007, SC-004).

use domain::content::{ContentId, ContentPath, Slug, Sticky};
use jiff::Timestamp;

use crate::index::{ContentIndex, IndexError, IndexedItem};

mod list;

pub use list::{ContentListing, ListError, ListedItem, list_content};

/// What visitors see in one index snapshot at one moment (FR-004 – FR-010). The moment is given,
/// never read from a clock, so the same snapshot and moment always give the same answers.
///
/// ```
/// use application::visibility::Visitors;
/// # fn check(index: &impl application::index::ContentIndex) -> Result<(), application::index::IndexError> {
/// let visitors = Visitors::new(index, jiff::Timestamp::UNIX_EPOCH);
/// let first_page = visitors.latest_posts(0, 20)?;
/// # let _ = first_page;
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Visitors<'a, I> {
    index: &'a I,
    moment: Timestamp,
}

impl<'a, I: ContentIndex> Visitors<'a, I> {
    /// What visitors see in `index` at `moment`.
    #[must_use]
    pub const fn new(index: &'a I, moment: Timestamp) -> Self {
        Self { index, moment }
    }

    /// The moment the answers are for.
    #[must_use]
    pub const fn moment(&self) -> Timestamp {
        self.moment
    }

    /// At most `limit` visible posts from position `offset`: the sticky ones newest first, then
    /// the others newest first. Consecutive windows give every post once (FR-009).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn latest_posts(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        // Only a damaged index fails, so the two queries are chained rather than returned early.
        self.index
            .visible_posts(self.moment, Sticky::Only, 0, u64::MAX)
            .and_then(|sticky| {
                let count = u64::try_from(sticky.len()).unwrap_or(u64::MAX);
                let mut posts: Vec<ContentId> = sticky.into_iter().skip(skip).take(take).collect();
                let taken = u64::try_from(posts.len()).unwrap_or(u64::MAX);
                self.index
                    .visible_posts(
                        self.moment,
                        Sticky::Not,
                        offset.saturating_sub(count),
                        limit - taken,
                    )
                    .map(|others| {
                        posts.extend(others);
                        posts
                    })
            })
    }

    /// At most `limit` visible posts from position `offset`, newest first, sticky or not.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn posts(&self, offset: u64, limit: u64) -> Result<Vec<ContentId>, IndexError> {
        self.index
            .visible_posts(self.moment, Sticky::Any, offset, limit)
    }

    /// The visible post with `slug`; a hidden post is answered as a missing one.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError> {
        self.index
            .post_by_slug(slug)
            .map(|found| self.visible(found))
    }

    /// The visible page with `slug` under `parent` (`None`: a top page); a hidden page is
    /// answered as a missing one.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn page_by_slug(
        &self,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        self.index
            .page_by_slug(parent, slug)
            .map(|found| self.visible(found))
    }

    /// The visible pages under `parent` (`None`: the top pages), by slug.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError> {
        self.index.children(parent).and_then(|children| {
            children
                .into_iter()
                .map(|id| {
                    self.index
                        .get(&id)
                        .map(|found| self.visible(found).map(|_| id))
                })
                .filter_map(Result::transpose)
                .collect()
        })
    }

    /// The first instant after the moment at which an item becomes visible, when the answers
    /// above may change; `None` when no item becomes visible later.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn next_change(&self) -> Result<Option<Timestamp>, IndexError> {
        self.index.next_change(self.moment)
    }

    /// `found` if visitors see it at the moment.
    fn visible(&self, found: Option<IndexedItem>) -> Option<IndexedItem> {
        found.filter(|item| item.visible_from.at(self.moment))
    }
}
