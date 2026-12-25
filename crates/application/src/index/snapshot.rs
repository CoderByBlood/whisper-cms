//! What an index answers, gathered whole: the definition of equivalent indexes (FR-010,
//! research R10), and the ancestors of a page.

use domain::address::{Address, AddressKey, Target};
use domain::policy::IdentityName;
use domain::redirect::StoredRedirect;
use std::collections::BTreeSet;

use domain::content::{
    ContentId, ContentItem, ContentKind, ContentPath, ContentType, ContentTypes, FieldValue,
    Sticky, TermId, TermPath,
};
use jiff::{SignedDuration, Timestamp};

use super::ports::{ContentIndex, IndexBuild, IndexError, IndexedItem, IndexedTerm, StoredContent};
use super::query::{Condition, Direction, FieldQuery, Test};

/// An item of a hierarchical kind (`None`: the top) and its children, in order.
pub type Children = (Option<ContentPath>, Vec<ContentId>);

/// What the index answers at one moment: for each dated kind in order, its visible items with
/// each filter (any, only sticky, not sticky); and the next change after it
/// (specs/011-publishing-states research R10, specs/013-custom-content-types FR-008).
pub type AtMoment = (Timestamp, Vec<[Vec<ContentId>; 3]>, Option<Timestamp>);

/// A term and its visible items of each kind at one moment, kinds in order
/// (specs/012-taxonomies contracts/library-api.md).
pub type Archive = (TermId, Vec<Vec<ContentId>>);

/// Two terms some post holds together, and the visible posts holding both at one moment.
pub type Filtered = ([TermId; 2], Vec<ContentId>);

/// What the index answers of terms at one moment: every term's archive, then every filter.
pub type TermsAtMoment = (Timestamp, Vec<Archive>, Vec<Filtered>);

/// A query of a kind by its fields and its answer (specs/013-custom-content-types FR-008).
pub type Queried = (ContentKind, FieldQuery, Vec<ContentId>);

/// The answers of the queries by field at one moment.
pub type QueriesAtMoment = (Timestamp, Vec<Queried>);

/// The answer of every query for every item of one index. Two indexes are equivalent when their
/// snapshots are equal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexSnapshot {
    /// The build record.
    pub build: IndexBuild,
    /// Each dated kind, in order, with every item of it newest first.
    pub dated: Vec<(ContentKind, Vec<ContentId>)>,
    /// Each hierarchical kind, in order, with each of its items that has children, or `None`
    /// for the top, and those children in order; from the top down, parents before their
    /// children.
    pub trees: Vec<(ContentKind, Vec<Children>)>,
    /// Every item found above, in identity order, with what looking it up gives, its custom
    /// fields included.
    pub items: Vec<(ContentId, Option<IndexedItem>)>,
    /// The stored content of each of those items (specs/030-site-search research R17).
    pub contents: Vec<Option<StoredContent>>,
    /// For every item found, what looking up its slug gives (under its parent, for an item of a
    /// hierarchical kind).
    pub slugs: Vec<(ContentId, Option<ContentId>)>,
    /// What the index answers at the first instant there is, at each instant an item found
    /// becomes visible, and at the nanosecond before each, in time order.
    pub visibility: Vec<AtMoment>,
    /// Every term of every taxonomy of the build, in order, with what looking it up gives.
    pub terms: Vec<(IndexedTerm, Option<IndexedTerm>)>,
    /// What the index answers of those terms at each moment of `visibility`.
    pub archives: Vec<TermsAtMoment>,
    /// At each moment of `visibility`, for each kind in order: for each queryable field, the
    /// items equal to each value an item found has, its default included, or for a list
    /// containing it; then those sorted by it both ways, unless it is a list.
    pub queries: Vec<QueriesAtMoment>,
    /// The address of every item found, every term, and every kind's listing, in key order,
    /// with what looking it up gives (specs/014-permalinks-url-resolution).
    pub addresses: Vec<(AddressKey, Option<Target>)>,
    /// At each moment of `visibility`, for each dated kind in order and each author of an item
    /// found, by name, that author's items of the kind visible then, newest first.
    pub authors: Vec<AuthorsAtMoment>,
    /// The redirects from every address, in key order, with what looking each up gives
    /// (specs/015-redirects).
    pub redirects: Vec<(StoredRedirect, Option<StoredRedirect>)>,
}

/// Each dated kind's items by each author, visible at one moment.
pub type AuthorsAtMoment = (Timestamp, Vec<(ContentKind, IdentityName, Vec<ContentId>)>);

/// The snapshot of `index`.
///
/// # Errors
///
/// Any error a query gives.
pub fn snapshot(index: &impl ContentIndex) -> Result<IndexSnapshot, IndexError> {
    let types = &index.build().types;
    let kinds: Vec<ContentKind> = types.kinds().collect();
    let dated_kinds: Vec<ContentKind> = types
        .iter()
        .filter(|declared| !declared.hierarchical())
        .map(ContentType::kind)
        .collect();
    let dated = dated_kinds
        .iter()
        .map(|kind| {
            index
                .newest_first(*kind, 0, u64::MAX)
                .map(|items| (*kind, items))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let trees = types
        .iter()
        .filter(|declared| declared.hierarchical())
        .map(|declared| tree(index, declared.kind()).map(|tree| (declared.kind(), tree)))
        .collect::<Result<Vec<_>, _>>()?;
    let ids: BTreeSet<ContentId> = dated
        .iter()
        .flat_map(|(_, items)| items)
        .chain(
            trees
                .iter()
                .flat_map(|(_, tree)| tree.iter().flat_map(|(_, children)| children)),
        )
        .cloned()
        .collect();
    let items = ids
        .iter()
        .map(|id| index.get(id).map(|item| (id.clone(), item)))
        .collect::<Result<Vec<_>, _>>()?;
    let contents = ids
        .iter()
        .map(|id| index.content(id))
        .collect::<Result<Vec<_>, _>>()?;
    let slugs = items
        .iter()
        .filter_map(|(id, item)| item.as_ref().map(|item| (id, item)))
        .map(|(id, item)| {
            let slug = &item.item.details().slug;
            let parent = match &item.item {
                ContentItem::Post(_) => None,
                ContentItem::Page(page) => page.parent(),
            };
            index
                .by_slug(item.item.kind(), parent, slug)
                .map(|found| (id.clone(), found.map(|found| found.item.id())))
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
        .map(|moment| at_moment(index, *moment, &dated_kinds))
        .collect::<Result<Vec<_>, _>>()?;
    let terms = all_terms(index)?;
    let ids: Vec<TermId> = terms
        .iter()
        .map(|(term, _)| term.term.id().clone())
        .collect();
    let pairs = pairs(&items);
    let archives = moments
        .iter()
        .map(|moment| terms_at_moment(index, *moment, &ids, &pairs, &kinds))
        .collect::<Result<Vec<_>, _>>()?;
    let addresses = stored_addresses(index, &items, &terms)?;
    let authors = moments
        .iter()
        .map(|moment| authors_at_moment(index, *moment, &dated_kinds, &items))
        .collect::<Result<Vec<_>, _>>()?;
    let queries = queries_at(index, &moments, &field_queries(types, &items))?;
    Ok(IndexSnapshot {
        build: index.build().clone(),
        dated,
        trees,
        items,
        contents,
        slugs,
        visibility,
        terms,
        archives,
        queries,
        addresses,
        authors,
        redirects: redirects(index)?,
    })
}

/// The answers of `asked` at each of `moments`.
fn queries_at(
    index: &impl ContentIndex,
    moments: &BTreeSet<Timestamp>,
    asked: &[(ContentKind, FieldQuery)],
) -> Result<Vec<QueriesAtMoment>, IndexError> {
    moments
        .iter()
        .map(|moment| {
            asked
                .iter()
                .map(|(kind, query)| {
                    index
                        .query(*moment, *kind, query, 0, u64::MAX)
                        .map(|found| (*kind, query.clone(), found))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(|answers| (*moment, answers))
        })
        .collect()
}

/// The address of each item of `items`, each term of `terms`, and each kind's listing, with
/// what `index` answers for it.
fn stored_addresses(
    index: &impl ContentIndex,
    items: &[(ContentId, Option<IndexedItem>)],
    terms: &[(IndexedTerm, Option<IndexedTerm>)],
) -> Result<Vec<(AddressKey, Option<Target>)>, IndexError> {
    let build = index.build();
    let addresses = build.addresses();
    let keys: BTreeSet<AddressKey> = items
        .iter()
        .filter_map(|(_, item)| item.as_ref().and_then(|item| item.address.as_ref()))
        .chain(terms.iter().map(|(term, _)| &term.address))
        .map(Address::key)
        .chain(
            build
                .types
                .kinds()
                .filter_map(|kind| addresses.listing(kind))
                .map(|listing| listing.key()),
        )
        .collect();
    keys.into_iter()
        .map(|key| index.by_address(&key).map(|target| (key, target)))
        .collect()
}

/// What `index` answers at `moment` of each author of `items`, for each of `kinds`.
fn authors_at_moment(
    index: &impl ContentIndex,
    moment: Timestamp,
    kinds: &[ContentKind],
    items: &[(ContentId, Option<IndexedItem>)],
) -> Result<AuthorsAtMoment, IndexError> {
    let names: BTreeSet<&IdentityName> = items
        .iter()
        .filter_map(|(_, item)| item.as_ref().map(|item| &item.item.details().author))
        .collect();
    kinds
        .iter()
        .flat_map(|kind| names.iter().map(move |name| (*kind, *name)))
        .map(|(kind, name)| {
            index
                .by_author(moment, kind, name, 0, u64::MAX)
                .map(|found| (kind, name.clone(), found))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|found| (moment, found))
}

/// The queries of [`IndexSnapshot::queries`], from `items`, of kinds of `types`.
fn field_queries(
    types: &ContentTypes,
    items: &[(ContentId, Option<IndexedItem>)],
) -> Vec<(ContentKind, FieldQuery)> {
    let mut queries = Vec::new();
    for declared in types.iter() {
        let kind = declared.kind();
        for (_, field) in declared.queryable() {
            let name = field.name();
            let list = field.options().list;
            let held: BTreeSet<FieldValue> = items
                .iter()
                .filter_map(|(_, item)| item.as_ref())
                .filter(|item| item.item.kind() == kind)
                .filter_map(|item| {
                    declared
                        .complete(&item.item.details().fields)
                        .get(name)
                        .cloned()
                })
                .flat_map(|value| match value {
                    FieldValue::List(values) => values,
                    value => vec![value],
                })
                .collect();
            queries.extend(held.into_iter().map(|value| {
                let test = if list {
                    Test::Contains(value)
                } else {
                    Test::Equals(value)
                };
                let condition = Condition {
                    field: name.clone(),
                    test,
                };
                (
                    kind,
                    FieldQuery {
                        conditions: vec![condition],
                        sort: None,
                    },
                )
            }));
            if !list {
                queries.extend(
                    [Direction::Ascending, Direction::Descending].map(|direction| {
                        (
                            kind,
                            FieldQuery {
                                conditions: Vec::new(),
                                sort: Some((name.clone(), direction)),
                            },
                        )
                    }),
                );
            }
        }
    }
    queries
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
    kinds: &[ContentKind],
) -> Result<TermsAtMoment, IndexError> {
    let archives = terms
        .iter()
        .map(|term| {
            kinds
                .iter()
                .map(|kind| index.term_items(moment, term, *kind, 0, u64::MAX))
                .collect::<Result<Vec<_>, _>>()
                .map(|archive| (term.clone(), archive))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    let filters = pairs
        .iter()
        .map(|pair| {
            index
                .filtered(moment, ContentKind::Post, pair, 0, u64::MAX)
                .map(|posts| (pair.clone(), posts))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((moment, archives, filters))
}

/// What `index` answers at `moment` of each of the dated `kinds`.
fn at_moment(
    index: &impl ContentIndex,
    moment: Timestamp,
    kinds: &[ContentKind],
) -> Result<AtMoment, IndexError> {
    let lists = kinds
        .iter()
        .map(|kind| {
            let visible = |which| index.visible(moment, *kind, which, 0, u64::MAX);
            Ok([
                visible(Sticky::Any)?,
                visible(Sticky::Only)?,
                visible(Sticky::Not)?,
            ])
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    Ok((moment, lists, index.next_change(moment)?))
}

/// The items of the hierarchical `kind` with children, from the top down; each item is visited
/// once, so a damaged index whose items form a loop still gives an answer.
fn tree(index: &impl ContentIndex, kind: ContentKind) -> Result<Vec<Children>, IndexError> {
    let mut tree = Vec::new();
    let mut seen = BTreeSet::new();
    let mut next = vec![None];
    while let Some(parent) = next.pop() {
        let children = index.children(kind, parent.as_ref(), None)?;
        let new: Vec<ContentPath> = children
            .iter()
            .filter(|child| child.kind() == kind && seen.insert(child.path().clone()))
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

/// Every redirect of `index`, in key order, with what looking each up gives.
fn redirects(
    index: &impl ContentIndex,
) -> Result<Vec<(StoredRedirect, Option<StoredRedirect>)>, IndexError> {
    index
        .redirects(None, u64::MAX)?
        .into_iter()
        .map(|redirect| {
            index
                .redirect(&redirect.address().key())
                .map(|found| (redirect, found))
        })
        .collect()
}
