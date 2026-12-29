//! An index whose rebuild was stopped between its commit and its merge: it has several segments, some
//! of them with deleted records (specs/030-site-search research R15).

use std::num::NonZeroUsize;

use adapter_index::SiteIndex;
use application::index::{
    Condition, ContentIndex, FieldQuery, INDEX_SCHEMA_VERSION, IndexRebuild, IndexStore,
    IndexedItem, Test,
};
use domain::content::{ContentItem, ContentKind, FieldName, FieldValue, TypeSlug, VisibleFrom};
use jiff::{SignedDuration, Timestamp};
use testkit::content::{
    indexed_terms, sample_custom_items, sample_field_types, sample_indexed_items,
};

use crate::files::build;

/// A post that visitors see from `hours` after a fixed instant on.
fn from(post: &IndexedItem, hours: i64) -> IndexedItem {
    let instant = Timestamp::UNIX_EPOCH + SignedDuration::from_hours(hours);
    IndexedItem {
        visible_from: VisibleFrom::From(instant),
        ..post.clone()
    }
}

#[test]
fn an_item_that_was_replaced_changes_nothing_at_its_old_moment() {
    let scratch = tempfile::tempdir().unwrap();
    // Each segment has two records, so that the one with the old item keeps the other post, and is
    // not dropped as a whole.
    let each = NonZeroUsize::new(2).unwrap();
    let index = SiteIndex::in_segments(scratch.path().to_path_buf(), each);
    let posts: Vec<IndexedItem> = sample_indexed_items()
        .into_iter()
        .filter(|item| matches!(item.item, ContentItem::Post(_)))
        .take(2)
        .collect();
    let [replaced, other] = posts.as_slice() else {
        panic!("the samples have two posts")
    };
    let build = build(INDEX_SCHEMA_VERSION);
    let at = |hours| Timestamp::UNIX_EPOCH + SignedDuration::from_hours(hours);
    // The new moment is before that of the other post, or after it.
    for (moment, changes) in [(2, [2, 3]), (4, [3, 4])] {
        let mut rebuild = index.rebuild(&build.types).unwrap();
        for item in [from(replaced, 1), from(other, 3), from(replaced, moment)] {
            rebuild.put(&item, None).unwrap();
        }
        rebuild.commit(&build).unwrap();
        let reader = index.open().unwrap();
        let [first, second] = changes;
        assert_eq!(reader.next_change(at(0)), Ok(Some(at(first))));
        assert_eq!(reader.next_change(at(first)), Ok(Some(at(second))));
        assert_eq!(reader.next_change(at(second)), Ok(None));
    }
}

#[test]
fn a_segment_without_items_adds_nothing_to_a_query() {
    let scratch = tempfile::tempdir().unwrap();
    let each = NonZeroUsize::new(1).unwrap();
    let index = SiteIndex::in_segments(scratch.path().to_path_buf(), each);
    let mut build = build(INDEX_SCHEMA_VERSION);
    build.types = sample_field_types();
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let value = |name: &str, value| (FieldName::new(name).unwrap(), value);
    let fields = [
        value("servings", FieldValue::Integer(2)),
        value("vegan", FieldValue::Boolean(true)),
    ];
    let items = sample_custom_items();
    let mut recipe = items
        .iter()
        .find(|item| item.item.kind() == recipes)
        .unwrap()
        .clone();
    recipe.item = recipe
        .item
        .with_fields(fields.clone().into_iter().collect());
    let recipe = from(&recipe, 0);
    let mut rebuild = index.rebuild(&build.types).unwrap();
    rebuild.put(&recipe, None).unwrap();
    for term in indexed_terms(&items) {
        rebuild.put_term(&term).unwrap();
    }
    rebuild.commit(&build).unwrap();
    let both = FieldQuery {
        conditions: fields
            .into_iter()
            .map(|(field, value)| Condition {
                field,
                test: Test::Equals(value),
            })
            .collect(),
        sort: None,
    };
    let reader = index.open().unwrap();
    assert_eq!(
        reader.query(Timestamp::MAX, recipes, &both, 0, 10),
        Ok(vec![recipe.item.id()])
    );
}
