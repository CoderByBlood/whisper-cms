//! What an index answers, gathered whole: the definition of equivalent indexes (FR-010,
//! research R10), and the ancestors of a page.

use std::collections::BTreeSet;

use domain::content::{ContentId, ContentItem, ContentKind, ContentPath, Sticky, TermId, TermPath};
use jiff::{SignedDuration, Timestamp};

use super::ports::{ContentIndex, IndexBuild, IndexError, IndexedItem, IndexedTerm};

/// A page (`None`: the top) and its child pages, in order.
pub type Children = (Option<ContentPath>, Vec<ContentId>);

/// What the index answers at one moment: the visible posts with each filter (any, only sticky,
/// not sticky), and the next change after it (specs/011-publishing-states research R10).
pub type AtMoment = (Timestamp, [Vec<ContentId>; 3], Option<Timestamp>);

/// A term and its visible posts and pages at one moment, in order
/// (specs/012-taxonomies contracts/library-api.md).
pub type Archive = (TermId, [Vec<ContentId>; 2]);

/// Two terms some post holds together, and the visible posts holding both at one moment.
pub type Filtered = ([TermId; 2], Vec<ContentId>);

/// What the index answers of terms at one moment: every term's archive, then every filter.
pub type TermsAtMoment = (Timestamp, Vec<Archive>, Vec<Filtered>);

/// The answer of every query for every item of one index. Two indexes are equivalent when their
/// snapshots are equal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexSnapshot {
    /// The build record.
    pub build: IndexBuild,
    /// Every post, newest first.
    pub posts: Vec<ContentId>,
    /// Each page that has children, or `None` for the top, with its children in order; from the
    /// top down, parents before their children.
    pub pages: Vec<Children>,
    /// Every post and page found above, in identity order, with what looking it up gives.
    pub items: Vec<(ContentId, Option<IndexedItem>)>,
    /// For every item found, what looking up its slug gives (under its parent, for a page).
    pub slugs: Vec<(ContentId, Option<ContentId>)>,
    /// What the index answers at the first instant there is, at each instant an item found
    /// becomes visible, and at the nanosecond before each, in time order.
    pub visibility: Vec<AtMoment>,
    /// Every term of every taxonomy of the build, in order, with what looking it up gives.
    pub terms: Vec<(IndexedTerm, Option<IndexedTerm>)>,
    /// What the index answers of those terms at each moment of `visibility`.
    pub archives: Vec<TermsAtMoment>,
}

/// The snapshot of `index`.
///
/// # Errors
///
/// Any error a query gives.
pub fn snapshot(index: &impl ContentIndex) -> Result<IndexSnapshot, IndexError> {
    let posts = index.posts_newest_first(0, u64::MAX)?;
    let pages = page_tree(index)?;
    let ids: BTreeSet<ContentId> = posts
        .iter()
        .chain(pages.iter().flat_map(|(_, children)| children))
        .cloned()
        .collect();
    let items = ids
        .iter()
        .map(|id| index.get(id).map(|item| (id.clone(), item)))
        .collect::<Result<Vec<_>, _>>()?;
    let slugs = items
        .iter()
        .filter_map(|(id, item)| item.as_ref().map(|item| (id, item)))
        .map(|(id, item)| {
            let slug = &item.item.details().slug;
            let found = match &item.item {
                ContentItem::Post(_) => index.post_by_slug(slug)?,
                ContentItem::Page(page) => index.page_by_slug(page.parent(), slug)?,
            };
            Ok((id.clone(), found.map(|found| found.item.id())))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    let moments: BTreeSet<Timestamp> = items
        .iter()
        .filter_map(|(_, item)| item.as_ref().and_then(|item| item.visible_from.instant()))
        .flat_map(|instant| {
            [
                instant.checked_sub(SignedDuration::from_nanos(1)).ok(),
                Some(instant),
            ]
        })
        .flatten()
        .chain([Timestamp::MIN])
        .collect();
    let visibility = moments
        .iter()
        .map(|moment| at_moment(index, *moment))
        .collect::<Result<Vec<_>, _>>()?;
    let terms = all_terms(index)?;
    let ids: Vec<TermId> = terms
        .iter()
        .map(|(term, _)| term.term.id().clone())
        .collect();
    let pairs = pairs(&items);
    let archives = moments
        .into_iter()
        .map(|moment| terms_at_moment(index, moment, &ids, &pairs))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(IndexSnapshot {
        build: index.build().clone(),
        posts,
        pages,
        items,
        slugs,
        visibility,
        terms,
        archives,
    })
}

/// Every term of every taxonomy of the build of `index`, with what looking it up gives.
fn all_terms(
    index: &impl ContentIndex,
) -> Result<Vec<(IndexedTerm, Option<IndexedTerm>)>, IndexError> {
    let mut all = Vec::new();
    for taxonomy in index.build().taxonomies.iter() {
        for term in index.terms(taxonomy.slug())? {
            let found = index.term(term.term.id())?;
            all.push((term, found));
        }
    }
    Ok(all)
}

/// Each two terms some post of `items` holds together, a term counting the terms above it.
fn pairs(items: &[(ContentId, Option<IndexedItem>)]) -> BTreeSet<[TermId; 2]> {
    let mut pairs = BTreeSet::new();
    for item in items.iter().filter_map(|(_, item)| item.as_ref()) {
        if item.item.kind() != ContentKind::Post {
            continue;
        }
        let held: BTreeSet<TermId> = item
            .terms
            .iter()
            .flat_map(|term| {
                std::iter::successors(Some(term.path().clone()), TermPath::parent)
                    .map(|path| TermId::new(term.taxonomy().clone(), path))
            })
            .collect();
        for first in &held {
            pairs.extend(
                held.range(first..)
                    .skip(1)
                    .map(|second| [first.clone(), second.clone()]),
            );
        }
    }
    pairs
}

/// What `index` answers of `terms` and `pairs` at `moment`.
fn terms_at_moment(
    index: &impl ContentIndex,
    moment: Timestamp,
    terms: &[TermId],
    pairs: &BTreeSet<[TermId; 2]>,
) -> Result<TermsAtMoment, IndexError> {
    let archive = |term: &TermId, kind| index.term_items(moment, term, kind, 0, u64::MAX);
    let archives = terms
        .iter()
        .map(|term| {
            Ok((
                term.clone(),
                [
                    archive(term, ContentKind::Post)?,
                    archive(term, ContentKind::Page)?,
                ],
            ))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    let filters = pairs
        .iter()
        .map(|pair| {
            index
                .filtered_posts(moment, pair, 0, u64::MAX)
                .map(|posts| (pair.clone(), posts))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((moment, archives, filters))
}

/// What `index` answers at `moment`.
fn at_moment(index: &impl ContentIndex, moment: Timestamp) -> Result<AtMoment, IndexError> {
    let visible = |which| index.visible_posts(moment, which, 0, u64::MAX);
    Ok((
        moment,
        [
            visible(Sticky::Any)?,
            visible(Sticky::Only)?,
            visible(Sticky::Not)?,
        ],
        index.next_change(moment)?,
    ))
}

/// The pages with children, from the top down; each page is visited once, so a damaged index
/// whose pages form a loop still gives an answer.
fn page_tree(index: &impl ContentIndex) -> Result<Vec<Children>, IndexError> {
    let mut tree = Vec::new();
    let mut seen = BTreeSet::new();
    let mut next = vec![None];
    while let Some(parent) = next.pop() {
        let children = index.children(parent.as_ref())?;
        let new: Vec<ContentPath> = children
            .iter()
            .filter(|child| child.kind() == ContentKind::Page && seen.insert(child.path().clone()))
            .map(|child| child.path().clone())
            .collect();
        next.extend(new.into_iter().rev().map(Some));
        if !children.is_empty() {
            tree.push((parent, children));
        }
    }
    Ok(tree)
}

/// The parent of the page `page`, its parent, and so on, nearest first; empty for a top page or
/// a page the index does not hold. Stops at a parent the index does not hold, and at a page
/// already seen.
///
/// # Errors
///
/// Any error a query gives.
pub fn ancestors(
    index: &impl ContentIndex,
    page: &ContentPath,
) -> Result<Vec<ContentId>, IndexError> {
    let mut found = Vec::new();
    let mut current = ContentId::new(ContentKind::Page, page.clone());
    let mut seen = BTreeSet::from([current.clone()]);
    while let Some(parent) = index.get(&current)?.and_then(|item| match item.item {
        ContentItem::Page(page) => page.parent().cloned(),
        ContentItem::Post(_) => None,
    }) {
        let parent = ContentId::new(ContentKind::Page, parent);
        if !seen.insert(parent.clone()) || index.get(&parent)?.is_none() {
            break;
        }
        found.push(parent.clone());
        current = parent;
    }
    Ok(found)
}
