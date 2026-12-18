//! What visitors see: the items of one index snapshot at one moment (specs/011-publishing-states
//! research R5). A hidden item is answered exactly as a missing one, so no answer tells a visitor
//! that an unpublished item exists (FR-007, SC-004).

use domain::content::{
    ContentId, ContentKind, ContentPath, Slug, Sticky, TaxonomySlug, TermId, TermPath,
};
use jiff::Timestamp;

use crate::index::{ContentIndex, IndexError, IndexedItem, IndexedTerm};

mod list;
mod terms;

pub use list::{ContentListing, ListError, ListedItem, list_content};
pub use terms::{ListedTaxonomy, ListedTerm, TermListing, list_terms};

/// The most terms one filter may name (FR-008).
pub const MAX_FILTER_TERMS: usize = 8;

/// Why a filter has no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FilterError {
    /// The filter names more terms than [`MAX_FILTER_TERMS`].
    #[error("a filter may name at most {max} terms, but this one names {found}")]
    TooManyTerms {
        /// The most terms allowed.
        max: usize,
        /// The terms named.
        found: usize,
    },
    /// The index cannot be read.
    #[error(transparent)]
    Index(#[from] IndexError),
}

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

    /// The term of `taxonomy` that `reference` names: its whole path, or the last slug of only one
    /// of its terms (FR-004). It is found even when it holds no visible item. Its counts are of
    /// the items visible at the moment, so they tell nothing of hidden ones (FR-010). `None` for a
    /// slug that names several terms, a reference naming none, or one that is not a path.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn term(
        &self,
        taxonomy: &TaxonomySlug,
        reference: &str,
    ) -> Result<Option<IndexedTerm>, IndexError> {
        let Ok(path) = TermPath::new(reference) else {
            return Ok(None);
        };
        let single = path.depth() == 1;
        self.index
            .term(&TermId::new(taxonomy.clone(), path))
            .and_then(|exact| match exact {
                Some(term) => Ok(Some(term)),
                None if single => self.index.terms(taxonomy).map(|terms| {
                    let mut named = terms
                        .into_iter()
                        .filter(|term| term.term.id().path().last() == reference);
                    named.next().filter(|_| named.next().is_none())
                }),
                None => Ok(None),
            })
            .and_then(|found| found.map(|term| self.visible_counts(term)).transpose())
    }

    /// At most `limit` visible items of `kind` holding `term` or a term below it, each once, from
    /// position `offset`: posts newest first, as [`Self::posts`], and pages by path. Consecutive
    /// windows give every item once; an unknown term holds none (FR-007).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn archive(
        &self,
        term: &TermId,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.index
            .term_items(self.moment, term, kind, offset, limit)
    }

    /// At most `limit` visible posts holding every one of `terms`, each counting the terms below
    /// it, newest first, from position `offset` (FR-008). Empty when `terms` is empty or names a
    /// term the index does not hold.
    ///
    /// # Errors
    ///
    /// [`FilterError::TooManyTerms`] beyond [`MAX_FILTER_TERMS`], and [`FilterError::Index`]
    /// with [`IndexError::Damaged`].
    pub fn filtered(
        &self,
        terms: &[TermId],
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, FilterError> {
        if terms.len() > MAX_FILTER_TERMS {
            return Err(FilterError::TooManyTerms {
                max: MAX_FILTER_TERMS,
                found: terms.len(),
            });
        }
        self.index
            .filtered_posts(self.moment, terms, offset, limit)
            .map_err(FilterError::from)
    }

    /// The terms the visible item `id` holds, as its file lists them, with the default category
    /// for a post that lists none; `None` for a hidden item, as for a missing one (FR-010).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn item_terms(&self, id: &ContentId) -> Result<Option<Vec<TermId>>, IndexError> {
        self.index
            .get(id)
            .map(|found| self.visible(found).map(|item| item.terms))
    }

    /// `term`, counting only the items visible at the moment.
    fn visible_counts(&self, term: IndexedTerm) -> Result<IndexedTerm, IndexError> {
        let id = term.term.id().clone();
        let count = |kind| {
            self.index
                .term_items(self.moment, &id, kind, 0, u64::MAX)
                .map(|items| u64::try_from(items.len()).unwrap_or(u64::MAX))
        };
        count(ContentKind::Post).and_then(|posts| {
            count(ContentKind::Page).map(|pages| IndexedTerm {
                posts,
                pages,
                ..term
            })
        })
    }

    /// `found` if visitors see it at the moment.
    fn visible(&self, found: Option<IndexedItem>) -> Option<IndexedItem> {
        found.filter(|item| item.visible_from.at(self.moment))
    }
}
