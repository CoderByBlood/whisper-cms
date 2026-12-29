//! What is told of changed content, and the events that tell it (specs/039-live-content-updates research R13).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use domain::address::Address;
use domain::content::{ContentChange, ContentKind, TypeSlug};
use domain::extension::{Capability, Event, EventLimits, EventName};
use proptest::prelude::*;
use serde_json::{Value, json};

fn at(path: &str) -> Address {
    Address::new(path.split('/').filter(|segment| !segment.is_empty())).unwrap()
}

/// The changes that `events` tell, one after the other, once the numbers of their parts are right.
fn told(events: &[Event]) -> Vec<Value> {
    let parts = events.len();
    let of = |(part, event): (usize, &Event)| {
        assert_eq!(event.name(), EventName::ContentChanged);
        assert!(event.data().len() <= EventLimits::EVENT);
        assert_eq!(event.cut(), [""; 0]);
        let data: Value = serde_json::from_str(event.data()).unwrap();
        assert_eq!(
            (&data["part"], &data["parts"]),
            (&json!(part), &json!(parts))
        );
        let changes = data["changes"].as_array().unwrap().clone();
        assert!((1..=Event::CHANGES).contains(&changes.len()));
        changes
    };
    (1..).zip(events).flat_map(of).collect()
}

#[test]
fn each_change_says_what_became_of_which_item() {
    let recipe = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let changes = [
        ContentChange::published(ContentKind::Post, at("2026/hello")),
        ContentChange::changed(ContentKind::Page, at("about"), at("about-us")),
        ContentChange::changed(ContentKind::Page, Address::home(), Address::home()),
        ContentChange::removed(recipe, at("recipes/Crème \"brûlée\"")),
    ];
    assert_eq!(
        told(&Event::changed(&changes)),
        [
            json!({"change": "published", "kind": "post", "address": "/2026/hello/"}),
            json!({"change": "changed", "kind": "page", "address": "/about/", "former": "/about-us/"}),
            json!({"change": "changed", "kind": "page", "address": "/"}),
            json!({"change": "removed", "kind": "recipes",
                "address": "/recipes/Cr%C3%A8me%20%22br%C3%BBl%C3%A9e%22/"}),
        ]
    );
    let former: Vec<_> = changes.iter().map(ContentChange::former).collect();
    assert_eq!(former, [None, Some(&at("about-us")), None, None]);
    assert_eq!(Event::changed(&[]), []);
}

/// They are told by kind, then by address.
#[test]
fn changes_have_an_order() {
    let post = |path| ContentChange::published(ContentKind::Post, at(path));
    let page = |path| ContentChange::removed(ContentKind::Page, at(path));
    let mut changes = [page("a"), post("b"), page("0"), post("a")];
    changes.sort();
    assert_eq!(changes, [post("a"), post("b"), page("0"), page("a")]);
}

#[test]
fn hearing_of_them_is_granted_apart() {
    let follows = Capability::FollowContent;
    assert_eq!(EventName::ContentChanged.needs(), Some(follows));
    assert_eq!(follows.import_module(), None);
    assert!(!EventName::ContentChanged.of_a_request());
    assert!(!EventName::OF_THEMES.contains(&EventName::ContentChanged));
    assert!(EventName::SENT.contains(&EventName::ContentChanged));
}

#[test]
fn fifty_are_told_at_once() {
    let post = |number: usize| ContentChange::published(ContentKind::Post, at(&number.to_string()));
    let changes: Vec<_> = (0..101).map(post).collect();
    for (count, parts) in [(1, 1), (50, 1), (51, 2), (100, 2), (101, 3)] {
        assert_eq!(Event::changed(&changes[..count]).len(), parts, "{count}");
    }
}

/// A part leaves 80 bytes for what is around its changes.
#[test]
fn a_part_is_as_full_as_it_can_be() {
    let change = |length: usize| {
        let change = ContentChange::published(ContentKind::Post, at(&"a".repeat(length)));
        let written = r#"{"change":"published","kind":"post","address":"//"}"#.len() + length;
        (change, written)
    };
    let (one, written) = change(5_000);
    let left = EventLimits::EVENT - 80 - 1 - 2 * written + 5_000;
    let parts = |length| Event::changed(&[one.clone(), change(length).0]).len();
    assert_eq!((parts(left), parts(left + 1)), (1, 2));
}

proptest! {
    /// Whatever their addresses, all are told, each once and in their order.
    #[test]
    fn all_are_told_in_parts_that_fit(lengths in prop::collection::vec((1_usize..2_000, 0_usize..2_000), 0..120)) {
        let long = |mark: &str, length: usize| at(&format!("{mark}{}", "x".repeat(length)));
        let changes: Vec<_> = { lengths.iter() }
            .map(|(now, before)| ContentChange::changed(ContentKind::Post, long("n", *now), long("b", *before)))
            .collect();
        let told = told(&Event::changed(&changes));
        prop_assert_eq!(told.len(), changes.len());
        for (told, change) in told.iter().zip(&changes) {
            prop_assert_eq!(&told["address"], &json!(change.address().to_string()));
            prop_assert_eq!(&told["former"], &json!(change.former().map(ToString::to_string)));
        }
    }
}
