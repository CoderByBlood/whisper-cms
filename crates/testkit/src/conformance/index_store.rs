//! The conformance suite of the `IndexStore` port (specs/010-content-index/contracts/library-api.md,
//! specs/011-publishing-states/contracts/library-api.md for `visible_posts` and `next_change`, and
//! specs/012-taxonomies/contracts/library-api.md for terms).

use std::collections::BTreeSet;

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, IndexedTerm, snapshot,
};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, Slug, Sticky, TaxonomySlug, TermId, TermPath,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};

use super::verdict;

const FIRST: [u8; 20] = [0x11; 20];
const SECOND: [u8; 20] = [0x22; 20];

/// The build record of `items` from `commit`.
fn build(commit: [u8; 20], zone: &TimeZoneName, items: &[IndexedItem]) -> IndexBuild {
    let count = |kind| {
        let count = items.iter().filter(|item| item.item.kind() == kind).count();
        u64::try_from(count).unwrap_or(u64::MAX)
    };
    IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        commit: CommitId::from_bytes(commit),
        zone: zone.clone(),
        posts: count(ContentKind::Post),
        pages: count(ContentKind::Page),
        taxonomies: crate::content::sample_taxonomies(),
    }
}

/// Replaces the index of `store` with `items` and `terms`, put in the order given, the terms
/// between the first item and the others, as `build`.
fn replace<'a>(
    store: &impl IndexStore,
    items: impl IntoIterator<Item = &'a IndexedItem>,
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> Result<(), IndexError> {
    let mut rebuild = store.rebuild()?;
    let mut items = items.into_iter();
    items
        .next()
        .map_or(Ok(()), |item| rebuild.put(item))
        .and_then(|()| terms.iter().try_for_each(|term| rebuild.put_term(term)))
        .and_then(|()| items.try_for_each(|item| rebuild.put(item)))
        .and_then(|()| rebuild.commit(build))
}

/// The posts of `items`, newest first: by date descending, then by identity; undated last.
fn newest_first(items: &[IndexedItem]) -> Vec<ContentId> {
    let mut posts: Vec<&IndexedItem> = items
        .iter()
        .filter(|item| item.item.kind() == ContentKind::Post)
        .collect();
    posts.sort_by(|a, b| {
        let date = |item: &IndexedItem| item.item.details().dates.date().map(ContentDate::instant);
        match (date(a), date(b)) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.item.id().cmp(&b.item.id()))
    });
    posts.into_iter().map(|item| item.item.id()).collect()
}

/// Whether every query of `index` answers as `items` say it should.
fn answers(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    let every_item = items
        .iter()
        .all(|item| index.get(&item.item.id()).as_ref() == Ok(&Some(item.clone())));
    let slugs = items.iter().all(|item| {
        let slug = &item.item.details().slug;
        let found = match &item.item {
            ContentItem::Post(_) => index.post_by_slug(slug),
            ContentItem::Page(page) => index.page_by_slug(page.parent(), slug),
        };
        found == Ok(Some(item.clone()))
    });
    // A slug no item has finds nothing, at the top and under every parent.
    let unknown = Slug::new("no-item-has-this-slug").is_ok_and(|slug| {
        index.post_by_slug(&slug) == Ok(None)
            && items.iter().all(|item| {
                index.page_by_slug(Some(item.item.path()), &slug) == Ok(None)
                    && index.page_by_slug(None, &slug) == Ok(None)
            })
    });
    let posts = newest_first(items);
    let all_posts = index.posts_newest_first(0, u64::MAX).as_ref() == Ok(&posts);
    let window = index.posts_newest_first(1, 2).as_ref()
        == Ok(&posts.iter().skip(1).take(2).cloned().collect());
    let past_end = index
        .posts_newest_first(u64::try_from(posts.len()).unwrap_or(u64::MAX), 5)
        .is_ok_and(|ids| ids.is_empty());
    let parents = items.iter().filter_map(|item| match &item.item {
        ContentItem::Page(page) => Some(page.parent()),
        ContentItem::Post(_) => None,
    });
    let children = parents.clone().chain([None]).all(|parent| {
        let mut expected: Vec<&IndexedItem> = items
            .iter()
            .filter(|item| matches!(&item.item, ContentItem::Page(page) if page.parent() == parent))
            .collect();
        expected.sort_by(|a, b| a.item.details().slug.cmp(&b.item.details().slug));
        let expected: Vec<ContentId> = expected.into_iter().map(|item| item.item.id()).collect();
        index.children(parent).as_ref() == Ok(&expected)
    });
    every_item && slugs && unknown && all_posts && window && past_end && children
}

/// The posts of `items` visible at `moment` that `which` takes, newest first: by the instant they
/// became visible descending, then by identity.
fn visible_at(items: &[IndexedItem], moment: Timestamp, which: Sticky) -> Vec<ContentId> {
    let mut posts: Vec<_> = items
        .iter()
        .filter_map(|item| match &item.item {
            ContentItem::Post(post)
                if item.visible_from.at(moment) && which.takes(post.sticky()) =>
            {
                Some((std::cmp::Reverse(item.visible_from), item.item.id()))
            }
            _ => None,
        })
        .collect();
    posts.sort();
    posts.into_iter().map(|(_, id)| id).collect()
}

/// The moments worth asking about: every instant an item becomes visible, the nanosecond before
/// it, and the first and last instants there are.
fn moments(items: &[IndexedItem]) -> Vec<Timestamp> {
    items
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(|instant| {
            [
                instant.checked_sub(SignedDuration::from_nanos(1)).ok(),
                Some(instant),
            ]
        })
        .flatten()
        .chain([Timestamp::MIN, Timestamp::MAX])
        .collect()
}

/// Whether `visible_posts` lists, at every moment worth asking about and for each filter, the
/// posts visible then, whole and in consecutive windows of two without repeats or gaps.
fn lists_visible_posts(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    moments(items).into_iter().all(|moment| {
        [Sticky::Any, Sticky::Only, Sticky::Not]
            .into_iter()
            .all(|which| {
                let expected = visible_at(items, moment, which);
                let windows: Result<Vec<Vec<ContentId>>, _> = (0..=expected.len())
                    .step_by(2)
                    .map(|offset| {
                        let offset = u64::try_from(offset).unwrap_or(u64::MAX);
                        index.visible_posts(moment, which, offset, 2)
                    })
                    .collect();
                let paged = windows.map(|windows| windows.concat());
                index.visible_posts(moment, which, 0, u64::MAX).as_ref() == Ok(&expected)
                    && paged.as_ref() == Ok(&expected)
                    && index
                        .visible_posts(moment, which, 0, 0)
                        .is_ok_and(|ids| ids.is_empty())
            })
    })
}

/// Whether `next_change` answers, at every moment worth asking about, the earliest instant after
/// it that any item becomes visible.
fn finds_next_change(index: &impl ContentIndex, items: &[IndexedItem]) -> bool {
    moments(items).into_iter().all(|after| {
        let expected = items
            .iter()
            .filter_map(|item| item.visible_from.instant())
            .filter(|instant| *instant > after)
            .min();
        index.next_change(after) == Ok(expected)
    })
}

/// Whether every query of `index` about terms answers as `terms` say it should: `terms` in path
/// order for each taxonomy and none for one without terms, and `term` for each and for none.
fn answers_terms(index: &impl ContentIndex, terms: &[IndexedTerm]) -> bool {
    let taxonomies: BTreeSet<&TaxonomySlug> =
        terms.iter().map(|t| t.term.id().taxonomy()).collect();
    let listed = taxonomies.into_iter().all(|taxonomy| {
        let mut expected: Vec<IndexedTerm> = terms
            .iter()
            .filter(|term| term.term.id().taxonomy() == taxonomy)
            .cloned()
            .collect();
        expected.sort_by(|a, b| a.term.id().cmp(b.term.id()));
        index.terms(taxonomy) == Ok(expected)
    });
    let found = terms
        .iter()
        .all(|term| index.term(term.term.id()) == Ok(Some(term.clone())));
    let nothing = unknown_term().is_some_and(|unknown| {
        index.term(&unknown) == Ok(None) && index.terms(unknown.taxonomy()) == Ok(Vec::new())
    });
    listed && found && nothing
}

/// A term no sample has, in a taxonomy none has.
fn unknown_term() -> Option<TermId> {
    TaxonomySlug::new("no-taxonomy")
        .ok()
        .zip(TermPath::new("no-term").ok())
        .map(|(taxonomy, path)| TermId::new(taxonomy, path))
}

/// The items of `kind` of `items` visible at `moment` holding every one of `terms`, each counting
/// the terms below it: posts newest first, pages by path; none when a term is not in `known`.
fn holding(
    items: &[IndexedItem],
    known: &[IndexedTerm],
    moment: Timestamp,
    terms: &[TermId],
    kind: ContentKind,
) -> Vec<ContentId> {
    let all_known = terms
        .iter()
        .all(|term| known.iter().any(|k| k.term.id() == term));
    let mut found: Vec<_> = items
        .iter()
        .filter(|item| all_known && item.item.kind() == kind && item.visible_from.at(moment))
        .filter(|item| {
            terms.iter().all(|term| {
                item.terms.iter().any(|held| {
                    held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())
                })
            })
        })
        .map(|item| {
            let newest =
                (kind == ContentKind::Post).then_some(std::cmp::Reverse(item.visible_from));
            (newest, item.item.id())
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, id)| id).collect()
}

/// Whether `query` gives `expected` whole, nothing for a limit of 0, and `expected` again in
/// consecutive windows of each size of `sizes`.
fn pages(
    expected: &[ContentId],
    sizes: &[u64],
    query: impl Fn(u64, u64) -> Result<Vec<ContentId>, IndexError>,
) -> bool {
    let whole = query(0, u64::MAX).as_deref() == Ok(expected);
    let none = query(0, 0).is_ok_and(|ids| ids.is_empty());
    let windows = sizes.iter().all(|&size| {
        let length = u64::try_from(expected.len()).unwrap_or(u64::MAX);
        let windows: Result<Vec<Vec<ContentId>>, _> = (0..=length / size)
            .map(|at| query(at * size, size))
            .collect();
        windows.map(|windows| windows.concat()).as_deref() == Ok(expected)
    });
    whole && none && windows
}

/// Whether `term_items` lists, at every moment worth asking about, for every term and one no item
/// has, and for each kind, the items holding it or a term below it visible then.
fn lists_term_items(
    index: &impl ContentIndex,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> bool {
    let asked: Vec<TermId> = terms
        .iter()
        .map(|term| term.term.id().clone())
        .chain(unknown_term())
        .collect();
    moments(items).into_iter().all(|moment| {
        asked.iter().all(|term| {
            ContentKind::ALL.into_iter().all(|kind| {
                let expected = holding(items, terms, moment, std::slice::from_ref(term), kind);
                pages(&expected, &[1, 2, 7], |offset, limit| {
                    index.term_items(moment, term, kind, offset, limit)
                })
            })
        })
    })
}

/// Whether `filtered_posts` lists, at every moment worth asking about, for no term, each pair of
/// terms, all of them, and a pair with one no item has, the posts holding all of them visible
/// then.
fn lists_filtered_posts(
    index: &impl ContentIndex,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> bool {
    let ids: Vec<TermId> = terms.iter().map(|term| term.term.id().clone()).collect();
    let pairs = ids.iter().enumerate().flat_map(|(at, first)| {
        ids.iter()
            .skip(at + 1)
            .map(move |second| vec![first.clone(), second.clone()])
    });
    let unknown: Vec<TermId> = ids.iter().take(1).cloned().chain(unknown_term()).collect();
    let filters: Vec<Vec<TermId>> = [Vec::new(), ids.clone(), unknown]
        .into_iter()
        .chain(pairs)
        .collect();
    moments(items).into_iter().all(|moment| {
        filters.iter().all(|filter| {
            let expected = if filter.is_empty() {
                Vec::new()
            } else {
                holding(items, terms, moment, filter, ContentKind::Post)
            };
            pages(&expected, &[2], |offset, limit| {
                index.filtered_posts(moment, filter, offset, limit)
            })
        })
    })
}

/// Whether two stores fresh from `fresh`, given `items` and `terms` in opposite orders, answer
/// the same.
fn order_free<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    build: &IndexBuild,
) -> bool {
    let in_order = fresh();
    let reversed = fresh();
    let backwards: Vec<IndexedTerm> = terms.iter().rev().cloned().collect();
    replace(&in_order, items, terms, build).is_ok()
        && replace(&reversed, items.iter().rev(), &backwards, build).is_ok()
        && in_order.open().and_then(|index| snapshot(&index))
            == reversed.open().and_then(|index| snapshot(&index))
}

/// Checks through the port only, with stores from `fresh` that each start empty, and `items`, a
/// valid set of at least three posts and pages whose dates mean instants in `zone`: that a new
/// store has no index; that a built index answers every query as the contract says and has the
/// build record it was given; that a reader keeps the index it opened while a later one commits;
/// that a rebuild dropped before its commit changes nothing; that a second rebuild while one runs
/// is refused with `InUse`; that a later `put` of the same identity replaces the earlier one; that
/// the order of `put`s does not change what the index answers; and that `visible_posts` and
/// `next_change` answer, at every instant an item becomes visible and the nanosecond before it,
/// as a reference computed from every item does; and that `terms` and `term` find each of `terms`,
/// the terms of `items` with their counts, and that `term_items` and `filtered_posts` answer at
/// those moments, whole and in windows, as a reference computed from every item and term does.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let fewer: Vec<IndexedItem> = items.iter().skip(1).cloned().collect();
    let (first, second) = (build(FIRST, zone, items), build(SECOND, zone, &fewer));
    let store = fresh();
    let missing = matches!(store.open(), Err(IndexError::Missing));
    let built = replace(&store, items, terms, &first).is_ok();
    let opened = store.open();
    let round_trip = opened
        .as_ref()
        .is_ok_and(|index| index.build() == &first && answers(index, items));
    let visible = opened
        .as_ref()
        .is_ok_and(|index| lists_visible_posts(index, items));
    let next = opened
        .as_ref()
        .is_ok_and(|index| finds_next_change(index, items));
    let (termed, archived, filtered) = opened.as_ref().map_or((false, false, false), |index| {
        (
            answers_terms(index, terms),
            lists_term_items(index, items, terms),
            lists_filtered_posts(index, items, terms),
        )
    });
    let kept = opened.as_ref().is_ok_and(|reader| {
        replace(&store, &fewer, terms, &second).is_ok()
            && reader.build() == &first
            && answers(reader, items)
            && store
                .open()
                .is_ok_and(|index| index.build() == &second && answers(&index, &fewer))
    });
    let before = store.open().and_then(|index| snapshot(&index));
    let dropped = store
        .rebuild()
        .is_ok_and(|mut rebuild| items.iter().all(|item| rebuild.put(item).is_ok()))
        && store.open().and_then(|index| snapshot(&index)) == before;
    let in_use = store
        .rebuild()
        .is_ok_and(|_running| matches!(store.rebuild(), Err(IndexError::InUse)))
        && store.rebuild().is_ok();
    let replaced = items.first().is_some_and(|item| {
        let mut changed = item.clone();
        changed.body.push_str("changed\n");
        let store = fresh();
        replace(&store, [&changed].into_iter().chain(items), terms, &first).is_ok()
            && store.open().is_ok_and(|index| answers(&index, items))
    });
    let same = order_free(&fresh, items, terms, &first);
    verdict(
        "IndexStore",
        [
            (
                missing,
                "a new store must have no index: open must fail with Missing",
            ),
            (
                built && round_trip,
                "a built index must answer every query as the contract says, with its build record",
            ),
            (
                built && visible,
                "visible_posts must list the posts visible at the moment, newest first, that the filter takes, in windows without repeats or gaps",
            ),
            (
                built && next,
                "next_change must give the earliest instant after the moment that an item becomes visible",
            ),
            (
                built && termed,
                "terms must list a taxonomy's terms in path order, and term must find each term by identity",
            ),
            (
                built && archived,
                "term_items must list the items of a term and the terms below it visible at the moment, each once, posts newest first and pages by path, in windows without repeats or gaps",
            ),
            (
                built && filtered,
                "filtered_posts must list the posts visible at the moment holding every term, newest first, in windows without repeats or gaps",
            ),
            (
                kept,
                "a reader must keep the index it opened while a later rebuild commits, and a new reader must see the new one",
            ),
            (
                dropped,
                "a rebuild dropped before its commit must change nothing",
            ),
            (
                in_use,
                "a second rebuild while one runs must fail with InUse, and succeed after it ends",
            ),
            (
                replaced,
                "a later put of the same identity must replace the earlier one",
            ),
            (
                same,
                "the order of puts must not change what the index answers",
            ),
        ],
    )
}
