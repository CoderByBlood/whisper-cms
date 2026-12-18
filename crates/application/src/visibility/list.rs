//! `list_content`: every item of the index with its status and whether visitors see it at a
//! moment, for administration (specs/011-publishing-states contracts/library-api.md, US5).

use std::collections::BTreeSet;

use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentPath, ContentStatus, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use crate::index::{ContentIndex, IndexBuild, IndexError, IndexStore, IndexedItem};

/// One item as `list_content` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedItem {
    /// The item.
    pub id: ContentId,
    /// Its status.
    pub status: ContentStatus,
    /// Its date, as written.
    pub date: Option<WrittenDate>,
    /// Whether it is a sticky post; never for a page.
    pub sticky: bool,
    /// Whether visitors see it at the moment.
    pub visible: bool,
}

/// Every item of an index, and whether visitors see it at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentListing {
    /// The commit the index was built from.
    pub commit: CommitId,
    /// The moment.
    pub moment: Timestamp,
    /// Every post, newest first, as administration lists them.
    pub posts: Vec<ListedItem>,
    /// Every page, depth first, each page's children by slug.
    pub pages: Vec<ListedItem>,
    /// The first instant after the moment at which an item becomes visible.
    pub next_change: Option<Timestamp>,
}

/// Why `list_content` could not list the content.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    /// The index is missing, stale, damaged, or in use.
    #[error(transparent)]
    Index(#[from] IndexError),
    /// The index was built from another commit than the one checked out.
    #[error(
        "the content index was built from commit {}, but {} is checked out; run `whisper rebuild-index`, then try again",
        short(index),
        short(checked_out)
    )]
    OtherCommit {
        /// The commit the index was built from.
        index: CommitId,
        /// The commit checked out.
        checked_out: CommitId,
    },
    /// The index was built with another time zone than the site's.
    #[error(
        "the content index was built with the time zone {}, but the site's is {}; run `whisper rebuild-index`, then try again",
        index.as_str(),
        site.as_str()
    )]
    OtherTimeZone {
        /// The time zone the index was built with.
        index: TimeZoneName,
        /// The site's time zone.
        site: TimeZoneName,
    },
    /// The index was built with other taxonomy declarations or another default category than
    /// the site's.
    #[error(
        "the content index was built with other taxonomies; run `whisper rebuild-index`, then try again"
    )]
    OtherTaxonomies,
}

impl ListError {
    /// A short, stable name for the error: the JSON `reason` of `whisper content list`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Index(IndexError::Missing) => "no_index",
            Self::Index(IndexError::Stale { .. }) => "stale_index",
            Self::Index(IndexError::Damaged { .. }) => "damaged_index",
            Self::Index(IndexError::InUse) => "in_use",
            Self::Index(IndexError::Unwritable { .. }) => "io",
            Self::OtherCommit { .. } => "other_commit",
            Self::OtherTimeZone { .. } => "other_time_zone",
            Self::OtherTaxonomies => "other_taxonomies",
        }
    }
}

/// The first twelve characters of `commit`.
fn short(commit: &CommitId) -> &str {
    let text = commit.as_str();
    text.get(..12).unwrap_or(text)
}

/// Every item of the index of `store` with its status and whether visitors see it at `moment`,
/// after checking that the index was built from `checked_out` with the time zone `zone`. Runs in
/// the span `whisper.content.list`, with the commit, the moment, and the numbers of posts and
/// pages listed.
///
/// # Errors
///
/// [`ListError::OtherCommit`], [`ListError::OtherTimeZone`], and [`ListError::Index`].
pub fn list_content<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    zone: &TimeZoneName,
    moment: Timestamp,
) -> Result<ContentListing, ListError> {
    let span = list_span(checked_out, moment);
    let listed = span.in_scope(|| {
        let index = store.open()?;
        same_build(index.build(), checked_out, zone)?;
        listing(&index, moment).map_err(ListError::from)
    });
    record(&span, listed.as_ref().ok());
    listed
}

/// Checks that `build` is of the commit `checked_out` and the time zone `zone`.
pub(super) fn same_build(
    build: &IndexBuild,
    checked_out: &CommitId,
    zone: &TimeZoneName,
) -> Result<(), ListError> {
    if &build.commit != checked_out {
        Err(ListError::OtherCommit {
            index: build.commit.clone(),
            checked_out: checked_out.clone(),
        })
    } else if &build.zone != zone {
        Err(ListError::OtherTimeZone {
            index: build.zone.clone(),
            site: zone.clone(),
        })
    } else {
        Ok(())
    }
}

/// The span of a listing; not generic, so it is made once whatever the store.
fn list_span(commit: &CommitId, moment: Timestamp) -> Span {
    tracing::info_span!(
        "whisper.content.list",
        commit = commit.as_str(),
        moment = %moment,
        posts = tracing::field::Empty,
        pages = tracing::field::Empty,
    )
}

/// Records how many posts and pages `listing` holds in `span`.
fn record(span: &Span, listing: Option<&ContentListing>) {
    if let Some(listing) = listing {
        span.record("posts", listing.posts.len());
        span.record("pages", listing.pages.len());
    }
}

/// The listing of `index` at `moment`. A failing query can only come from a damaged index, so
/// the steps are chained rather than returned early.
fn listing(index: &impl ContentIndex, moment: Timestamp) -> Result<ContentListing, IndexError> {
    let all = |ids: Vec<ContentId>| {
        ids.into_iter()
            .map(|id| index.get(&id))
            .filter_map(Result::transpose)
            .map(|item| item.map(|item| listed(&item, moment)))
            .collect::<Result<Vec<_>, IndexError>>()
    };
    index
        .posts_newest_first(0, u64::MAX)
        .and_then(&all)
        .and_then(|posts| {
            depth_first(index)
                .and_then(&all)
                .map(|pages| (posts, pages))
        })
        .and_then(|(posts, pages)| {
            index.next_change(moment).map(|next_change| ContentListing {
                commit: index.build().commit.clone(),
                moment,
                posts,
                pages,
                next_change,
            })
        })
}

/// `indexed` as listed at `moment`.
fn listed(indexed: &IndexedItem, moment: Timestamp) -> ListedItem {
    let details = indexed.item.details();
    ListedItem {
        id: indexed.item.id(),
        status: details.status,
        date: details.dates.date().map(ContentDate::written),
        sticky: matches!(&indexed.item, ContentItem::Post(post) if post.sticky()),
        visible: indexed.visible_from.at(moment),
    }
}

/// Every page of `index`, depth first, each page's children by slug.
fn depth_first(index: &impl ContentIndex) -> Result<Vec<ContentId>, IndexError> {
    let mut pages = Vec::new();
    below(index, None, &mut BTreeSet::new(), &mut pages).map(|()| pages)
}

/// Adds the pages under `parent` and their own, depth first, to `pages`; each page is visited
/// once, so a damaged index whose pages form a loop still gives an answer.
fn below(
    index: &impl ContentIndex,
    parent: Option<&ContentPath>,
    seen: &mut BTreeSet<ContentId>,
    pages: &mut Vec<ContentId>,
) -> Result<(), IndexError> {
    index.children(parent).and_then(|children| {
        let new: Vec<ContentId> = children
            .into_iter()
            .filter(|child| seen.insert(child.clone()))
            .collect();
        new.into_iter().try_for_each(|child| {
            pages.push(child.clone());
            below(index, Some(child.path()), seen, pages)
        })
    })
}
