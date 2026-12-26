//! The items before and after one, in an index of several segments and among many items, answered as the
//! in-memory index answers them.

use std::num::NonZeroUsize;

use adapter_index::SiteIndex;
use application::index::{
    Around, ContentIndex, INDEX_SCHEMA_VERSION, IndexRebuild, IndexStore, IndexedItem,
};
use domain::content::ContentId;
use jiff::{SignedDuration, Timestamp};
use testkit::content::generated_indexed_items;
use testkit::fakes::FakeIndexStore;

use crate::files::build;

/// `store` holding `items`, opened.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn built<S: IndexStore>(store: &S, items: &[IndexedItem]) -> S::Index {
    let build = build(INDEX_SCHEMA_VERSION);
    let mut rebuild = store.rebuild(&build.types).unwrap();
    for item in items {
        rebuild.put(item, None).unwrap();
    }
    rebuild.commit(&build).unwrap();
    store.open().unwrap()
}

/// What is around each of `items` at `moment`.
fn all(
    index: &impl ContentIndex,
    items: &[IndexedItem],
    moment: Timestamp,
) -> Vec<(ContentId, Around)> {
    let around = |item: &IndexedItem| {
        let id = item.item.id();
        index.around(moment, &id).map(|around| (id, around))
    };
    items.iter().flat_map(around).collect()
}

/// An instant `hours` after the one that generated posts count from.
fn at(hours: i64) -> Timestamp {
    Timestamp::UNIX_EPOCH
        + SignedDuration::from_secs(1_780_272_000)
        + SignedDuration::from_hours(hours)
}

#[test]
fn many_items_of_which_several_share_an_instant_are_answered_as_the_model_answers_them() {
    let posts: Vec<(u8, i16, bool, u8)> = (0_u8..200)
        .map(|n| (n % 4, i16::from(n % 48) - 24, n % 11 == 0, n))
        .collect();
    let items = generated_indexed_items(&posts);
    let scratch = tempfile::tempdir().unwrap();
    let one = built(&SiteIndex::new(scratch.path().to_path_buf()), &items);
    let scratch = tempfile::tempdir().unwrap();
    let each = NonZeroUsize::new(7).unwrap();
    let several = SiteIndex::in_segments(scratch.path().to_path_buf(), each);
    let several = built(&several, &items);
    let model = built(&FakeIndexStore::default(), &items);
    let mut with_both = 0;
    for hours in [-100, -10, 0, 100] {
        let moment = at(hours);
        let expected = all(&model, &items, moment);
        assert_eq!(expected.len(), items.len());
        assert_eq!(all(&one, &items, moment), expected, "{moment}");
        assert_eq!(all(&several, &items, moment), expected, "{moment}");
        let both = |around: &Around| around.older.is_some() && around.newer.is_some();
        with_both += expected.iter().filter(|(_, around)| both(around)).count();
    }
    assert!(with_both > 100, "only {with_both} items have both");
}

#[test]
fn an_item_that_was_replaced_is_at_its_new_place_only() {
    let post = |hours| (2, hours, false, 0);
    // The first one was between the others.
    let mut items = generated_indexed_items(&[post(2), post(1), post(3)]);
    items.truncate(3);
    let moved = generated_indexed_items(&[post(4)]);
    items.extend(moved.into_iter().take(1));
    let ids: Vec<ContentId> = items.iter().map(|item| item.item.id()).collect();
    let [moved, first, second, again] = ids.as_slice() else {
        panic!("there are three posts, and one of them again")
    };
    assert_eq!(moved, again);
    let scratch = tempfile::tempdir().unwrap();
    let each = NonZeroUsize::new(2).unwrap();
    let index = built(
        &SiteIndex::in_segments(scratch.path().to_path_buf(), each),
        &items,
    );
    let around = |older: Option<&ContentId>, newer: Option<&ContentId>| {
        Ok(Around {
            older: older.cloned(),
            newer: newer.cloned(),
        })
    };
    let now = at(5);
    assert_eq!(index.around(now, first), around(None, Some(second)));
    assert_eq!(index.around(now, second), around(Some(first), Some(moved)));
    assert_eq!(index.around(now, moved), around(Some(second), None));
    // Before it is seen again, it is as if it were not there.
    let now = at(3);
    assert_eq!(index.around(now, second), around(Some(first), None));
    assert_eq!(index.around(now, moved), around(None, None));
}
