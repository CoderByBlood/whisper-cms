//! `list_content`: every item of the index with its status and whether visitors see it at a
//! moment, for administration (specs/011-publishing-states contracts/library-api.md, US5).

use domain::address::Address;
use std::collections::BTreeSet;

use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
};

use crate::content::SiteRules;
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use super::Visitors;
use crate::index::{ContentIndex, IndexBuild, IndexError, IndexStore, IndexedItem, PROGRAM};

/// One item as `list_content` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedItem {
    /// The item.
    pub id: ContentId,
    /// Its status.
    pub status: ContentStatus,
    /// Its date.
    pub date: Option<ContentDate>,
    /// Whether it is a sticky item of a dated kind; never for a hierarchical one.
    pub sticky: bool,
    /// Whether visitors see it at the moment.
    pub visible: bool,
    /// Its canonical address, if it has one (specs/014-permalinks-url-resolution).
    pub address: Option<Address>,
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
    /// The items of each declared type, by slug, in their kind's order.
    pub custom: Vec<ListedKind>,
    /// The first instant after the moment at which an item becomes visible.
    pub next_change: Option<Timestamp>,
}

/// The items of one declared type, as `list_content` lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedKind {
    /// The type's kind.
    pub kind: ContentKind,
    /// Whether its items have parents, as pages do, rather than dates.
    pub hierarchical: bool,
    /// Its items: newest first when dated, depth first when hierarchical.
    pub items: Vec<ListedItem>,
}

/// Why `list_content` could not list the content.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    /// The index is missing, stale, damaged, or in use.
    #[error(transparent)]
    Index(#[from] IndexError),
    /// The index was built by another version of WhisperCMS, which may have read or cleaned content in another way.
    #[error(
        "the content index was built by WhisperCMS {index}, and this is {program}; run `whisper rebuild-index`, then try again"
    )]
    OtherProgram {
        /// The version that built the index.
        index: String,
        /// This version.
        program: &'static str,
    },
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
    /// The index was built with other content types, taxonomy declarations, permalinks, or redirects,
    /// or another default category, than the site's.
    #[error(
        "the content index was built with another configuration of the site's types, taxonomies, permalinks, or redirects, or with other components; run `whisper rebuild-index`, then try again"
    )]
    OtherConfiguration,
}

impl ListError {
    /// A short, stable name for the error: the JSON `reason` of `whisper content list`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Index(IndexError::Missing) => "no_index",
            Self::Index(IndexError::Stale { .. }) => "stale_index",
            Self::Index(IndexError::Damaged { .. }) => "damaged_index",
            // Neither happens to a reader.
            Self::Index(IndexError::InUse | IndexError::Unwritable { .. }) => "io",
            Self::OtherProgram { .. } => "other_program",
            Self::OtherCommit { .. } => "other_commit",
            Self::OtherTimeZone { .. } => "other_time_zone",
            Self::OtherConfiguration => "other_configuration",
        }
    }
}

/// The first twelve characters of `commit`.
fn short(commit: &CommitId) -> &str {
    let text = commit.as_str();
    text.get(..12).unwrap_or(text)
}

/// Every item of the index of `store`, or only those of `kind`, with its status and whether
/// visitors see it at `moment`, after checking that the index was built from `checked_out` with
/// the time zone, the content types, the taxonomies, and the permalinks of `rules`, which its
/// addresses depend on. Runs in the span `whisper.content.list`, with
/// the commit, the moment, and the numbers of posts, pages, and custom items listed.
///
/// # Errors
///
/// [`ListError::OtherCommit`], [`ListError::OtherTimeZone`], [`ListError::OtherConfiguration`],
/// and [`ListError::Index`].
pub fn list_content<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
    moment: Timestamp,
    kind: Option<ContentKind>,
) -> Result<ContentListing, ListError> {
    let span = list_span(checked_out, moment);
    let listed = span.in_scope(|| {
        let index = store.open()?;
        same_site(index.build(), checked_out, rules)?;
        listing(&index, moment, kind).map_err(ListError::from)
    });
    record(&span, listed.as_ref().ok());
    listed
}

/// Checks that this WhisperCMS made `build`, of the commit `checked_out`, and that it has the time zone, the content types,
/// the taxonomies, the permalinks, the language, and the permitted HTML of `rules`, which what it stores depends on.
pub(crate) fn same_site(
    build: &IndexBuild,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
) -> Result<(), ListError> {
    same_build(build, checked_out, rules.zone).and_then(|()| {
        if (&build.types, &build.permalinks, &build.taxonomies)
            == (rules.types, rules.permalinks, rules.taxonomies)
            && build.redirects == rules.redirects.digest(rules.base)
            && build.html == rules.html.digest()
            && build.language.as_ref() == rules.language
            && build.components == rules.components.digest()
            && build.library == rules.library.digest(rules.base)
        {
            Ok(())
        } else {
            Err(ListError::OtherConfiguration)
        }
    })
}

/// Checks that this WhisperCMS made `build`, of the commit `checked_out` and the time zone `zone`.
pub(super) fn same_build(
    build: &IndexBuild,
    checked_out: &CommitId,
    zone: &TimeZoneName,
) -> Result<(), ListError> {
    if build.program != PROGRAM {
        Err(ListError::OtherProgram {
            index: build.program.clone(),
            program: PROGRAM,
        })
    } else if &build.commit != checked_out {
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
        custom = tracing::field::Empty,
    )
}

/// Records how many posts, pages, and custom items `listing` holds in `span`.
fn record(span: &Span, listing: Option<&ContentListing>) {
    if let Some(listing) = listing {
        span.record("posts", listing.posts.len());
        span.record("pages", listing.pages.len());
        span.record(
            "custom",
            listing
                .custom
                .iter()
                .map(|kind| kind.items.len())
                .sum::<usize>(),
        );
    }
}

/// The listing of `index` at `moment`, of every kind its build declares or only `only`. A
/// failing query can only come from a damaged index, so the steps are chained rather than
/// returned early.
fn listing(
    index: &impl ContentIndex,
    moment: Timestamp,
    only: Option<ContentKind>,
) -> Result<ContentListing, IndexError> {
    let mut found = ContentListing {
        commit: index.build().commit.clone(),
        moment,
        posts: Vec::new(),
        pages: Vec::new(),
        custom: Vec::new(),
        next_change: None,
    };
    index
        .build()
        .types
        .iter()
        .filter(|declared| only.is_none_or(|kind| kind == declared.kind()))
        .try_for_each(|declared| {
            let kind = declared.kind();
            let hierarchical = declared.hierarchical();
            kind_items(index, kind, hierarchical, moment).map(|items| match kind {
                ContentKind::Post => found.posts = items,
                ContentKind::Page => found.pages = items,
                ContentKind::Custom(_) => found.custom.push(ListedKind {
                    kind,
                    hierarchical,
                    items,
                }),
            })
        })
        .and_then(|()| index.next_change(moment))
        .map(|next_change| ContentListing {
            next_change,
            ..found
        })
}

/// The items of `kind` at `moment`: newest first when dated, depth first when `hierarchical`.
fn kind_items(
    index: &impl ContentIndex,
    kind: ContentKind,
    hierarchical: bool,
    moment: Timestamp,
) -> Result<Vec<ListedItem>, IndexError> {
    let ids = if hierarchical {
        depth_first(index, kind)
    } else {
        index.newest_first(kind, 0, u64::MAX)
    };
    ids.and_then(|ids| {
        ids.into_iter()
            .map(|id| index.get(&id))
            .filter_map(Result::transpose)
            .map(|item| item.map(|item| listed(index, &item, moment)))
            .collect()
    })
}

/// `indexed` as listed at `moment`.
fn listed(index: &impl ContentIndex, indexed: &IndexedItem, moment: Timestamp) -> ListedItem {
    let visible = Visitors::new(index, moment).visible(Some(indexed.clone()));
    let details = indexed.item.details();
    ListedItem {
        id: indexed.item.id(),
        status: details.status,
        date: details.dates.date().copied(),
        sticky: matches!(&indexed.item, ContentItem::Post(post) if post.sticky()),
        visible: visible.is_some(),
        address: visible.map_or_else(|| indexed.address.clone(), |item| item.address),
    }
}

/// Every item of the hierarchical `kind` of `index`, depth first, each item's children by slug.
fn depth_first(index: &impl ContentIndex, kind: ContentKind) -> Result<Vec<ContentId>, IndexError> {
    let mut pages = Vec::new();
    below(index, kind, None, &mut BTreeSet::new(), &mut pages).map(|()| pages)
}

/// Adds the items of `kind` under `parent` and their own, depth first, to `pages`; each item is
/// visited once, so a damaged index whose items form a loop still gives an answer.
fn below(
    index: &impl ContentIndex,
    kind: ContentKind,
    parent: Option<&ContentPath>,
    seen: &mut BTreeSet<ContentId>,
    pages: &mut Vec<ContentId>,
) -> Result<(), IndexError> {
    index.children(kind, parent, None).and_then(|children| {
        let new: Vec<ContentId> = children
            .into_iter()
            .filter(|child| seen.insert(child.clone()))
            .collect();
        new.into_iter().try_for_each(|child| {
            pages.push(child.clone());
            below(index, kind, Some(child.path()), seen, pages)
        })
    })
}
