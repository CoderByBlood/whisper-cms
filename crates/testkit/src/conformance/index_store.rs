//! The conformance suite of the `IndexStore` port (specs/010-content-index/contracts/library-api.md,
//! and specs/011-publishing-states/contracts/library-api.md for `visible_posts` and `next_change`).

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, snapshot,
};
use domain::configuration::TimeZoneName;
use domain::content::{ContentDate, ContentId, ContentItem, ContentKind, Slug, Sticky};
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
    }
}

/// Replaces the index of `store` with `items`, put in the order given, as `build`.
fn replace<'a>(
    store: &impl IndexStore,
    items: impl IntoIterator<Item = &'a IndexedItem>,
    build: &IndexBuild,
) -> Result<(), IndexError> {
    let mut rebuild = store.rebuild()?;
    items.into_iter().try_for_each(|item| rebuild.put(item))?;
    rebuild.commit(build)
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

/// Checks through the port only, with stores from `fresh` that each start empty, and `items`, a
/// valid set of at least three posts and pages whose dates mean instants in `zone`: that a new
/// store has no index; that a built index answers every query as the contract says and has the
/// build record it was given; that a reader keeps the index it opened while a later one commits;
/// that a rebuild dropped before its commit changes nothing; that a second rebuild while one runs
/// is refused with `InUse`; that a later `put` of the same identity replaces the earlier one; that
/// the order of `put`s does not change what the index answers; and that `visible_posts` and
/// `next_change` answer, at every instant an item becomes visible and the nanosecond before it,
/// as a reference computed from every item does.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check<S: IndexStore>(
    fresh: impl Fn() -> S,
    items: &[IndexedItem],
    zone: &TimeZoneName,
) -> Result<(), String> {
    let fewer: Vec<IndexedItem> = items.iter().skip(1).cloned().collect();
    let (first, second) = (build(FIRST, zone, items), build(SECOND, zone, &fewer));
    let store = fresh();
    let missing = matches!(store.open(), Err(IndexError::Missing));
    let built = replace(&store, items, &first).is_ok();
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
    let kept = opened.as_ref().is_ok_and(|reader| {
        replace(&store, &fewer, &second).is_ok()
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
        replace(&store, [&changed].into_iter().chain(items), &first).is_ok()
            && store.open().is_ok_and(|index| answers(&index, items))
    });
    let in_order = fresh();
    let reversed = fresh();
    let same = replace(&in_order, items, &first).is_ok()
        && replace(&reversed, items.iter().rev(), &first).is_ok()
        && in_order.open().and_then(|index| snapshot(&index))
            == reversed.open().and_then(|index| snapshot(&index));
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
