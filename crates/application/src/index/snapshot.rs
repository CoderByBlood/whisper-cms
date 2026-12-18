//! What an index answers, gathered whole: the definition of equivalent indexes (FR-010,
//! research R10), and the ancestors of a page.

use std::collections::BTreeSet;

use domain::content::{ContentId, ContentItem, ContentKind, ContentPath};

use super::ports::{ContentIndex, IndexBuild, IndexError, IndexedItem};

/// A page (`None`: the top) and its child pages, in order.
pub type Children = (Option<ContentPath>, Vec<ContentId>);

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
    Ok(IndexSnapshot {
        build: index.build().clone(),
        posts,
        pages,
        items,
        slugs,
    })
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
