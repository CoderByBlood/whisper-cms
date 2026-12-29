//! What visitors see: the items of one index snapshot at one moment (specs/011-publishing-states
//! research R5). A hidden item is answered exactly as a missing one, so no answer tells a visitor
//! that an unpublished item exists (FR-007, SC-004).

use std::cmp::Reverse;

use domain::address::{Address, FrontPage, InForce, Target};
use domain::content::{
    ContentDate, ContentId, ContentKind, ContentPath, Fields, Slug, Sticky, Taxonomy, TaxonomySlug,
    TermId, TermPath,
};
use domain::discovery::DiscoveryFiles;
use domain::feed::FeedOf;
use jiff::Timestamp;

use crate::index::{
    ContentIndex, FieldQuery, IndexError, IndexedItem, IndexedTerm, Matches, QueryError, Search,
};

use crate::serving::Validity;

mod list;
mod redirects;
mod render;
mod resolve;
mod terms;
mod types;

pub(crate) use list::same_site;
pub use list::{ContentListing, ListError, ListedItem, ListedKind, list_content};
pub use redirects::{ListedRedirect, RedirectReport, list_redirects};
pub use render::{ContentReport, RenderError, render_content};
pub use resolve::{AddressReport, resolve_address};
pub use terms::{Counted, ListedTaxonomy, ListedTerm, TermListing, list_terms};
pub use types::{ListedType, TypeListing, list_types};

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
    files: DiscoveryFiles,
}

impl<'a, I: ContentIndex> Visitors<'a, I> {
    /// What visitors see in `index` at `moment`.
    #[must_use]
    pub const fn new(index: &'a I, moment: Timestamp) -> Self {
        let files = DiscoveryFiles {
            sitemap: false,
            top_of_host: false,
            icon: false,
        };
        Self {
            index,
            moment,
            files,
        }
    }

    /// The same visitors, on a site that also has `files` for crawlers, which are not in the index.
    #[must_use]
    pub const fn with_files(self, files: DiscoveryFiles) -> Self {
        Self { files, ..self }
    }

    /// The index they are found in.
    #[must_use]
    pub const fn index(&self) -> &'a I {
        self.index
    }

    /// At most `limit` of the items that `search` finds, from position `offset`, as
    /// [`ContentIndex::search`] says.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn search(
        &self,
        search: &Search<'_>,
        offset: u64,
        limit: u64,
    ) -> Result<Matches, IndexError> {
        self.index.search(self.moment, search, offset, limit)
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
        self.items(ContentKind::Post, offset, limit)
    }

    /// At most `limit` visible items of `kind` from position `offset`, in its main listing: a
    /// dated kind's sticky items newest first, then the others newest first, as
    /// [`Self::latest_posts`]; a hierarchical kind's depth first, each item's children by slug
    /// after it, as pages are. Consecutive windows give every item once; a kind the site does
    /// not have has none (specs/013-custom-content-types US3).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn items(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        if self.index.build().types.is_hierarchical(kind) == Some(true) {
            return self
                .depth_first(kind, None, skip.saturating_add(take), Vec::new())
                .map(|all| all.into_iter().skip(skip).take(take).collect());
        }
        self.latest(kind, offset, limit)
    }

    /// `found`, then the visible items of `kind` below `parent`, depth first, until there are
    /// `wanted`: the walk stops there, so the first page of a large tree reads only the items it
    /// shows and their siblings' identities.
    fn depth_first(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        wanted: usize,
        found: Vec<ContentId>,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.index
            .children(kind, parent, None)
            .and_then(|children| {
                children.into_iter().try_fold(found, |found, id| {
                    if found.len() >= wanted {
                        Ok(found)
                    } else {
                        self.index
                            .get(&id)
                            .and_then(|item| self.below(kind, id, item, wanted, found))
                    }
                })
            })
    }

    /// `found`, then `id` and the visible items below it, depth first, until there are `wanted`,
    /// if `item`, the item of `id`, is visible; `found` otherwise, since a hidden item hides
    /// every item below it.
    fn below(
        &self,
        kind: ContentKind,
        id: ContentId,
        item: Option<IndexedItem>,
        wanted: usize,
        mut found: Vec<ContentId>,
    ) -> Result<Vec<ContentId>, IndexError> {
        if self.visible(item).is_none() {
            return Ok(found);
        }
        let path = id.path().clone();
        found.push(id);
        self.depth_first(kind, Some(&path), wanted, found)
    }

    /// [`Self::items`] of the dated `kind`: sticky first.
    fn latest(
        &self,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(usize::MAX);
        // Only a damaged index fails, so the two queries are chained rather than returned early.
        self.index
            .visible(self.moment, kind, Sticky::Only, 0, u64::MAX)
            .and_then(|sticky| {
                let count = u64::try_from(sticky.len()).unwrap_or(u64::MAX);
                let mut posts: Vec<ContentId> = sticky.into_iter().skip(skip).take(take).collect();
                let taken = u64::try_from(posts.len()).unwrap_or(u64::MAX);
                self.index
                    .visible(
                        self.moment,
                        kind,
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
            .visible(self.moment, ContentKind::Post, Sticky::Any, offset, limit)
    }

    /// At most `limit` visible items of the dated `kind`, newest first, whether sticky or not; none of a
    /// hierarchical kind, which has no such order.
    pub(crate) fn newest(
        &self,
        kind: ContentKind,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.index.visible(self.moment, kind, Sticky::Any, 0, limit)
    }

    /// The visible post with `slug`; a hidden post is answered as a missing one.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn post_by_slug(&self, slug: &Slug) -> Result<Option<IndexedItem>, IndexError> {
        self.item_by_slug(ContentKind::Post, None, slug)
    }

    /// The visible item of `kind` with `slug`, under `parent` for a hierarchical kind (`None`:
    /// a top item; a dated kind's items have none); a hidden item is answered as a missing one.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn item_by_slug(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
        slug: &Slug,
    ) -> Result<Option<IndexedItem>, IndexError> {
        self.index
            .by_slug(kind, parent, slug)
            .map(|found| self.visible(found))
    }

    /// The custom fields of the visible item `id`, each field it does not give with its
    /// default; `None` for a hidden item, as for a missing one.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn fields(&self, id: &ContentId) -> Result<Option<Fields>, IndexError> {
        self.item(id)
            .map(|found| found.map(|item| self.completed(&item)))
    }

    /// The visible item `id`; `None` for a hidden one, as for a missing one.
    pub(crate) fn item(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.index.get(id).map(|found| self.visible(found))
    }

    /// [`Self::item`] with an empty body, for who reads many.
    pub(crate) fn described(&self, id: &ContentId) -> Result<Option<IndexedItem>, IndexError> {
        self.index.described(id).map(|found| self.visible(found))
    }

    /// The custom fields of `item`, each field it does not give with its default.
    pub(crate) fn completed(&self, item: &IndexedItem) -> Fields {
        let given = &item.item.details().fields;
        let types = &self.index.build().types;
        types.get(item.item.kind()).map_or_else(
            || given.clone(),
            |declared| declared.complete(given).into_owned(),
        )
    }

    /// At most `limit` visible items of `kind` meeting `query`, from position `offset`, as
    /// [`ContentIndex::query`] orders them; a query its kind's declarations refuse is never asked
    /// (specs/013-custom-content-types research R10).
    ///
    /// # Errors
    ///
    /// The [`QueryError`] that names the field of a refused query; [`QueryError::UnknownKind`]
    /// for a kind the site does not have; [`QueryError::Index`] when the index cannot answer.
    pub fn query(
        &self,
        kind: ContentKind,
        query: &FieldQuery,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, QueryError> {
        let declared =
            self.index
                .build()
                .types
                .get(kind)
                .ok_or_else(|| QueryError::UnknownKind {
                    kind: kind.folder().to_owned(),
                })?;
        query.check(declared)?;
        Ok(self.index.query(self.moment, kind, query, offset, limit)?)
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
        self.item_by_slug(ContentKind::Page, parent, slug)
    }

    /// The visible pages under `parent` (`None`: the top pages), by slug.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn children(&self, parent: Option<&ContentPath>) -> Result<Vec<ContentId>, IndexError> {
        self.visible_children(ContentKind::Page, parent)
    }

    /// The visible items of the hierarchical `kind` under `parent`, by slug.
    pub(crate) fn visible_children(
        &self,
        kind: ContentKind,
        parent: Option<&ContentPath>,
    ) -> Result<Vec<ContentId>, IndexError> {
        self.index.children(kind, parent, Some(self.moment))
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

    /// The last instant, at or before the moment, at which an item became visible; `None` when there is
    /// none. What visitors see has been the same since.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn last_change(&self) -> Result<Option<Timestamp>, IndexError> {
        // The index says what comes after an instant, so the last one is found by halves.
        let next = |after| {
            let next = self.index.next_change(after);
            next.map(|next| next.filter(|next| *next <= self.moment))
        };
        let mut last = next(Timestamp::MIN)?;
        let mut none_after = self.moment;
        while let Some(known) = last.filter(|known| *known < none_after) {
            let between =
                known.as_nanosecond() + (none_after.as_nanosecond() - known.as_nanosecond()) / 2;
            // Between two instants of the range there is one of the range.
            let middle = Timestamp::from_nanosecond(between).unwrap_or(known);
            match next(middle)? {
                Some(later) => last = Some(later),
                None => none_after = middle,
            }
        }
        Ok(last)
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
            .filtered(self.moment, ContentKind::Post, terms, offset, limit)
            .map_err(FilterError::from)
    }

    /// The kinds whose items the archive or listing `target` shows, each paged on its own: every kind that
    /// a term's taxonomy classifies, and else the one that it is of. An item, the search page, and a feed
    /// have none.
    #[must_use]
    pub fn kinds(&self, target: &Target) -> Vec<ContentKind> {
        match target {
            Target::Item(_) | Target::Search | Target::Feed(_) => Vec::new(),
            Target::Term(term) => {
                let taxonomy = self.index.build().taxonomies.get(term.taxonomy());
                let kinds = taxonomy.into_iter().flat_map(Taxonomy::kinds);
                kinds.copied().collect()
            }
            Target::Listing(kind) | Target::Date { kind, .. } | Target::Author { kind, .. } => {
                vec![*kind]
            }
        }
    }

    /// At most `limit` of the visible items of `kind` that the archive or listing `target` holds, from
    /// position `offset`, in its order (specs/025-theme-runtime research R6). Those of a listing, a
    /// date, and an author are of the kind that it is of, whatever `kind` says.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn held(
        &self,
        target: &Target,
        kind: ContentKind,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ContentId>, IndexError> {
        match target {
            Target::Item(_) | Target::Search | Target::Feed(_) => Ok(Vec::new()),
            Target::Term(term) => self.archive(term, kind, offset, limit),
            Target::Listing(kind) => self.items(*kind, offset, limit),
            Target::Date { kind, date } => {
                let (from, until) = date.range(&self.index.build().zone);
                self.index
                    .between(self.moment, *kind, from, until, offset, limit)
            }
            Target::Author { kind, name } => {
                self.index
                    .by_author(self.moment, *kind, name, offset, limit)
            }
        }
    }

    /// At most `limit` items for the feed of `of`: of the items that its page shows and that have a date,
    /// the newest first, and those with the same date as the page has them. Sticky items have no
    /// advantage. Nothing tells of an item that visitors do not see, not even their number
    /// (specs/031-feeds research R2).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn entries(&self, of: &FeedOf, limit: u64) -> Result<Vec<IndexedItem>, IndexError> {
        let page = of.page();
        let types = &self.index.build().types;
        let mut dated = Vec::new();
        for kind in self.kinds(&page) {
            // Items with parents are not listed by date, so that all have to be read.
            let ids = if types.is_hierarchical(kind) == Some(true) {
                self.held(&page, kind, 0, u64::MAX)
            } else if matches!(page, Target::Listing(_)) {
                self.index.visible(self.moment, kind, Sticky::Any, 0, limit)
            } else {
                self.held(&page, kind, 0, limit)
            };
            for id in ids? {
                let item = self.item(&id)?;
                let date = item
                    .as_ref()
                    .and_then(|item| item.item.details().dates.date());
                dated.extend(date.map(ContentDate::instant).zip(item));
            }
        }
        dated.sort_by_key(|(date, _)| Reverse(*date));
        dated.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(dated.into_iter().map(|(_, item)| item).collect())
    }

    /// How many items [`Self::held`] gives in all.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn count(&self, target: &Target, kind: ContentKind) -> Result<u64, IndexError> {
        self.held(target, kind, 0, u64::MAX)
            .map(|items| u64::try_from(items.len()).unwrap_or(u64::MAX))
    }

    /// The canonical address of the visible item `id`; `None` for a hidden or missing item, as
    /// for one without an address (specs/014-permalinks-url-resolution). That of the front page is the
    /// home address.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn address(&self, id: &ContentId) -> Result<Option<Address>, IndexError> {
        self.index
            .get(id)
            .map(|found| self.visible(found).and_then(|item| item.address))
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
        let custom = term
            .custom
            .keys()
            .map(|slug| count(ContentKind::Custom(*slug)).map(|count| (*slug, count)))
            .collect::<Result<_, _>>();
        count(ContentKind::Post).and_then(|posts| {
            count(ContentKind::Page).and_then(|pages| {
                custom.map(|custom| IndexedTerm {
                    posts,
                    pages,
                    custom,
                    ..term
                })
            })
        })
    }

    /// The item `id` as [`Self::item`] gives it, and the moments at which that is the same.
    pub(crate) fn item_noting(
        &self,
        id: &ContentId,
    ) -> Result<(Option<IndexedItem>, Validity), IndexError> {
        self.index.get(id).map(|found| {
            let visible_from = found.as_ref().map(|item| item.visible_from);
            let validity = visible_from.map(|from| Validity::of(from, self.moment));
            (self.visible(found), validity.unwrap_or_default())
        })
    }

    /// `found` if visitors see it at the moment, at the address that it has for them: the home address for
    /// the front page.
    fn visible(&self, found: Option<IndexedItem>) -> Option<IndexedItem> {
        let mut item = found.filter(|item| item.visible_from.at(self.moment))?;
        let front = self.index.build().permalinks.front.as_ref();
        if front.is_some_and(|front| front.is(&item.item.id())) {
            item.address = Some(Address::home());
        }
        Some(item)
    }

    /// The front page that is in force at the moment, if the site names one and visitors see it
    /// (specs/032-default-theme research R2). A site that names none has nothing read.
    pub(crate) fn front(&self) -> Result<Option<InForce>, IndexError> {
        let front = self.index.build().permalinks.front.as_ref();
        let Some((front, page)) = front.map(|front| (front, front.page())) else {
            return Ok(None);
        };
        let posts = front.posts();
        self.address(&page).and_then(|seen| {
            // While visitors do not see the front page, neither page counts.
            let posts = posts.filter(|_| seen.is_some());
            let posts = posts.map(|posts| self.address(&posts)).transpose();
            posts.map(|posts| {
                seen.map(|_| InForce {
                    page,
                    posts: posts.flatten(),
                })
            })
        })
    }

    /// The posts page, if one is in force at the moment.
    pub(crate) fn posts_page(&self) -> Result<Option<IndexedItem>, IndexError> {
        let posts = self.index.build().permalinks.front.as_ref();
        let posts = posts.and_then(FrontPage::posts);
        self.front().and_then(|front| {
            let posts = front.and_then(|front| front.posts).and(posts);
            posts.map_or(Ok(None), |posts| self.item(&posts))
        })
    }

    /// The address of `target` at the moment, whether or not visitors see something there; `None` for an
    /// item but the front page, and for what has none. Whoever needs the address of the listing of the
    /// posts asks here, as the build record does not know the moment.
    pub(crate) fn address_now(&self, target: &Target) -> Result<Option<Address>, IndexError> {
        let addresses = self.index.build().addresses();
        match target {
            Target::Listing(ContentKind::Post) => {
                { self.front() }.map(|front| addresses.at_front(front.as_ref()).target(target))
            }
            _ => Ok(addresses.target(target)),
        }
    }
}
