//! The rules about the whole site: unique slugs and paths, known authors, and the page hierarchy
//! (research R7).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::policy::IdentityName;

use super::{
    ContentId, ContentItem, ContentKind, ContentPath, FieldName, FieldValue, Page, Post, Slug,
};

/// The most levels a page hierarchy may have.
pub const MAX_PAGE_LEVELS: usize = 10;

/// Why an item does not fit with the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// Another post, or another page with the same parent, has the same slug.
    DuplicateSlug {
        /// The slug.
        slug: Slug,
        /// The other item, the first in path order other than this one.
        other: ContentId,
    },
    /// Another file's path differs only in case or Unicode composed form.
    DuplicatePath {
        /// The other item.
        other: ContentId,
    },
    /// The author is not an admin in the policy.
    UnknownAuthor {
        /// The author.
        author: IdentityName,
    },
    /// The parent is not an item of the item's kind.
    UnknownParent {
        /// The parent named.
        parent: ContentPath,
        /// Whether, for a page, a post has that path.
        is_post: bool,
    },
    /// The page is its own ancestor.
    PageCycle {
        /// The pages of the loop, each the parent of the one before, starting with the first in
        /// path order. Shared by every page of the loop.
        pages: Arc<[ContentPath]>,
    },
    /// The page is more than [`MAX_PAGE_LEVELS`] levels deep.
    PageTooDeep {
        /// Its level, the top being 1.
        levels: usize,
    },
    /// A reference field names no item: no file of the site has that kind and path
    /// (specs/013-custom-content-types research R6). A hidden item, or one whose file is
    /// invalid, is still an item.
    UnknownReference {
        /// The field.
        field: FieldName,
        /// The item it names.
        target: ContentId,
    },
}

/// One item's conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentConflict {
    /// The item's place in the list checked.
    pub index: usize,
    /// The item.
    pub id: ContentId,
    /// What is wrong.
    pub conflict: Conflict,
}

/// Items that fit together: no two of a kind share a slug or a path, every author is known, and
/// every hierarchical item's ancestors are items of its kind, without loops, at most ten levels
/// deep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentSet {
    items: BTreeMap<ContentId, ContentItem>,
}

impl ContentSet {
    /// Checks `items` together. `others` are the identities of files that exist but are not
    /// valid: they still take their paths, and a parent among them is not unknown. Authors are
    /// checked against `authors` when it is given. Time is proportional to the number of items.
    ///
    /// Returns the items without a conflict, and every conflict in item identity order (then
    /// list order), the same whatever the order of `items`. A page whose parent has a conflict
    /// is kept; [`ContentSet::ancestors`] stops where the set does.
    #[must_use]
    pub fn check(
        items: Vec<ContentItem>,
        others: &[ContentId],
        authors: Option<&BTreeSet<IdentityName>>,
    ) -> (Self, Vec<ContentConflict>) {
        let ids: Vec<ContentId> = items.iter().map(ContentItem::id).collect();
        let mut found: Vec<(usize, Conflict)> = Vec::new();
        paths(&ids, others, &mut found);
        slugs(&items, &ids, &mut found);
        if let Some(authors) = authors {
            for (index, item) in items.iter().enumerate() {
                let author = &item.details().author;
                if !authors.contains(author) {
                    found.push((
                        index,
                        Conflict::UnknownAuthor {
                            author: author.clone(),
                        },
                    ));
                }
            }
        }
        hierarchy(&items, others, &mut found);
        references(&items, &ids, others, &mut found);
        let conflicted: BTreeSet<usize> = found.iter().map(|(index, _)| *index).collect();
        let mut conflicts: Vec<ContentConflict> = found
            .into_iter()
            .filter_map(|(index, conflict)| {
                ids.get(index).map(|id| ContentConflict {
                    index,
                    id: id.clone(),
                    conflict,
                })
            })
            .collect();
        conflicts.sort_by(|a, b| (&a.id, a.index).cmp(&(&b.id, b.index)));
        let items = items
            .into_iter()
            .enumerate()
            .filter(|(index, _)| !conflicted.contains(index))
            .map(|(_, item)| (item.id(), item))
            .collect();
        (Self { items }, conflicts)
    }

    /// The dated items, as posts, of every dated kind, in identity order.
    pub fn posts(&self) -> impl Iterator<Item = &Post> {
        self.items.values().filter_map(|item| match item {
            ContentItem::Post(post) => Some(post),
            ContentItem::Page(_) => None,
        })
    }

    /// The hierarchical items, as pages, of every hierarchical kind, in identity order.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.items.values().filter_map(|item| match item {
            ContentItem::Page(page) => Some(page),
            ContentItem::Post(_) => None,
        })
    }

    /// Every item, in identity order.
    pub fn items(&self) -> impl Iterator<Item = &ContentItem> {
        self.items.values()
    }

    /// How many items of `kind` there are.
    #[must_use]
    pub fn count(&self, kind: ContentKind) -> usize {
        self.items.keys().filter(|id| id.kind() == kind).count()
    }

    /// The item with identity `id`.
    #[must_use]
    pub fn get(&self, id: &ContentId) -> Option<&ContentItem> {
        self.items.get(id)
    }

    /// How many items there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The ancestors of the hierarchical item of `kind` at `path` that are in the set, nearest
    /// first.
    #[must_use]
    pub fn ancestors(&self, kind: ContentKind, path: &ContentPath) -> Vec<&Page> {
        let mut ancestors = Vec::new();
        let mut next = self.page(kind, path).and_then(Page::parent);
        while let Some(page) = next.and_then(|parent| self.page(kind, parent)) {
            ancestors.push(page);
            next = page.parent();
        }
        ancestors
    }

    fn page(&self, kind: ContentKind, path: &ContentPath) -> Option<&Page> {
        match self.get(&ContentId::new(kind, path.clone())) {
            Some(ContentItem::Page(page)) => Some(page),
            _ => None,
        }
    }
}

/// A file in a group of paths: its identity, and its place in the list when it is a valid item.
type Member<'a> = (&'a ContentId, Option<usize>);

/// Paths that a case-insensitive or normalizing file system would see as one.
fn paths(ids: &[ContentId], others: &[ContentId], found: &mut Vec<(usize, Conflict)>) {
    let mut groups: BTreeMap<(ContentKind, String), Vec<Member<'_>>> = BTreeMap::new();
    let members = ids
        .iter()
        .enumerate()
        .map(|(index, id)| (id, Some(index)))
        .chain(others.iter().map(|id| (id, None)));
    for (id, index) in members {
        groups
            .entry((id.kind(), id.path().folded()))
            .or_default()
            .push((id, index));
    }
    for group in groups.values_mut().filter(|group| group.len() > 1) {
        group.sort_by(|a, b| a.0.cmp(b.0));
        for (place, (_, index)) in group.iter().enumerate() {
            let other = group.iter().enumerate().find(|(p, _)| *p != place);
            if let (Some(index), Some((_, (other, _)))) = (index, other) {
                found.push((
                    *index,
                    Conflict::DuplicatePath {
                        other: (*other).clone(),
                    },
                ));
            }
        }
    }
}

/// Slugs shared by two posts, or by two pages with the same parent.
fn slugs(items: &[ContentItem], ids: &[ContentId], found: &mut Vec<(usize, Conflict)>) {
    let mut groups: BTreeMap<(ContentKind, Option<&ContentPath>, &Slug), Vec<usize>> =
        BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let parent = match item {
            ContentItem::Page(page) => page.parent(),
            ContentItem::Post(_) => None,
        };
        groups
            .entry((item.kind(), parent, &item.details().slug))
            .or_default()
            .push(index);
    }
    for ((_, _, slug), group) in groups.iter_mut().filter(|(_, group)| group.len() > 1) {
        group.sort_by_key(|&index| ids.get(index));
        for &index in group.iter() {
            let other = group.iter().find(|&&other| other != index);
            let other = other.and_then(|&other| ids.get(other));
            found.extend(other.map(|other| {
                let conflict = Conflict::DuplicateSlug {
                    slug: (*slug).clone(),
                    other: other.clone(),
                };
                (index, conflict)
            }));
        }
    }
}

/// References to items no file of the site holds, each once per field and target, in field order.
fn references(
    items: &[ContentItem],
    ids: &[ContentId],
    others: &[ContentId],
    found: &mut Vec<(usize, Conflict)>,
) {
    let known: BTreeSet<&ContentId> = ids.iter().chain(others).collect();
    for (index, item) in items.iter().enumerate() {
        let mut named: BTreeSet<(&FieldName, &ContentId)> = BTreeSet::new();
        for (field, value) in item.details().fields.iter() {
            let values = match value {
                FieldValue::List(values) => values.as_slice(),
                single => std::slice::from_ref(single),
            };
            for target in values.iter().filter_map(|value| match value {
                FieldValue::Reference(target) if !known.contains(target) => Some(target),
                _ => None,
            }) {
                named.insert((field, target));
            }
        }
        found.extend(named.into_iter().map(|(field, target)| {
            (
                index,
                Conflict::UnknownReference {
                    field: field.clone(),
                    target: target.clone(),
                },
            )
        }));
    }
}

/// Unknown parents, loops, and pages too deep, in one pass over the parent links.
fn hierarchy(items: &[ContentItem], others: &[ContentId], found: &mut Vec<(usize, Conflict)>) {
    let pages: Vec<(usize, &Page)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| match item {
            ContentItem::Page(page) => Some((index, page)),
            ContentItem::Post(_) => None,
        })
        .collect();
    let mut by_path: BTreeMap<(ContentKind, &ContentPath), usize> = BTreeMap::new();
    for (place, (_, page)) in pages.iter().enumerate() {
        by_path.entry((page.kind(), page.path())).or_insert(place);
    }
    let existing: BTreeSet<(ContentKind, &ContentPath)> = others
        .iter()
        .map(|id| (id.kind(), id.path()))
        .chain(items.iter().map(|item| (item.kind(), item.path())))
        .collect();
    let known = |kind: ContentKind, path: &ContentPath| existing.contains(&(kind, path));
    let parent_of = |place: usize| {
        pages
            .get(place)
            .and_then(|(_, page)| page.parent().map(|parent| (page.kind(), parent)))
            .and_then(|key| by_path.get(&key).copied())
    };
    for (index, page) in &pages {
        if let Some(parent) = page.parent()
            && !known(page.kind(), parent)
        {
            let is_post = page.kind() == ContentKind::Page && known(ContentKind::Post, parent);
            let conflict = Conflict::UnknownParent {
                parent: parent.clone(),
                is_post,
            };
            found.push((*index, conflict));
        }
    }
    // 0: not seen; 1: on the current walk; 2: done, with its level if it reaches a top page.
    let mut state = vec![0_u8; pages.len()];
    let mut levels: Vec<Option<usize>> = vec![None; pages.len()];
    for start in 0..pages.len() {
        let mut walk: Vec<usize> = Vec::new();
        let mut current = start;
        let mut base: Option<usize> = loop {
            match state.get(current).copied() {
                Some(0) => {
                    mark(&mut state, current, 1);
                    walk.push(current);
                    if let Some(next) = parent_of(current) {
                        current = next;
                    } else {
                        let top = pages
                            .get(current)
                            .is_some_and(|(_, p)| p.parent().is_none());
                        break top.then_some(0);
                    }
                }
                Some(1) => {
                    let at = walk.iter().position(|&p| p == current).unwrap_or_default();
                    let cycle = walk.split_off(at);
                    looped(&pages, &cycle, found);
                    for &place in &cycle {
                        mark(&mut state, place, 2);
                    }
                    break None;
                }
                _ => break levels.get(current).copied().flatten(),
            }
        };
        for &place in walk.iter().rev() {
            base = base.map(|level| level + 1);
            mark(&mut levels, place, base);
            mark(&mut state, place, 2);
            if let (Some(levels), Some((index, _))) = (base, pages.get(place))
                && levels > MAX_PAGE_LEVELS
            {
                found.push((*index, Conflict::PageTooDeep { levels }));
            }
        }
    }
}

/// The conflict of each page of the loop `cycle`, given in parent order.
fn looped(pages: &[(usize, &Page)], cycle: &[usize], found: &mut Vec<(usize, Conflict)>) {
    let paths: Vec<ContentPath> = cycle
        .iter()
        .filter_map(|&place| pages.get(place).map(|(_, page)| page.path().clone()))
        .collect();
    let first = paths
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.cmp(b.1))
        .map_or(0, |(at, _)| at);
    let shared: Arc<[ContentPath]> = paths
        .iter()
        .skip(first)
        .chain(paths.iter().take(first))
        .cloned()
        .collect();
    found.extend(
        cycle
            .iter()
            .filter_map(|&place| pages.get(place))
            .map(|(index, _)| {
                let pages = Arc::clone(&shared);
                (*index, Conflict::PageCycle { pages })
            }),
    );
}

/// Sets `values[place]` to `value`; `place` is always in range.
fn mark<T: Copy>(values: &mut [T], place: usize, value: T) {
    values
        .get_mut(place)
        .into_iter()
        .for_each(|slot| *slot = value);
}
