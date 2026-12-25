//! Contract tests of reusing rendered content (specs/018-server-runtime FR-021, FR-022, SC-007,
//! data-model.md `Validity`).

use std::sync::Arc;

use application::content::SiteRules;
use application::index::IndexError;
use application::serving::{AnswerError, Validity};
use application::visibility::Visitors;
use domain::content::{ContentKind, TypeSlug, VisibleFrom};
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::fakes::FakeMarkup;
use testkit::resolution::moments;

use crate::served::{BLOG, Sample, Served, id};
use crate::themed::{post, site};

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap_or_default()
}

#[test]
fn a_result_that_no_moment_changes_holds_always() {
    for visible_from in [VisibleFrom::Always, VisibleFrom::Never] {
        let validity = Validity::of(visible_from, at(5));
        assert_eq!(validity, Validity::default());
        assert!(validity.holds(Timestamp::MIN) && validity.holds(Timestamp::MAX));
    }
}

#[test]
fn a_result_holds_from_the_last_change_until_the_next() {
    let item = Validity::of(VisibleFrom::From(at(3)), at(5));
    let linked = Validity::of(VisibleFrom::From(at(9)), at(5));
    let both = item.and(linked);
    assert_eq!((both.from, both.until), (Some(at(3)), Some(at(9))));
    let held: Vec<i64> = (0..12).filter(|second| both.holds(at(*second))).collect();
    assert_eq!(held, (3..9).collect::<Vec<_>>());
}

proptest! {
    /// Two moments have the same result exactly when no item changes between them: for any items,
    /// what is valid at one moment holds at another only if each item is seen alike at both.
    #[test]
    fn a_validity_holds_exactly_while_every_item_is_seen_alike(
        changes in prop::collection::vec(prop::option::of(0_i64..12), 0..6),
        moment in 0_i64..12,
    ) {
        let items: Vec<VisibleFrom> = changes
            .into_iter()
            .map(|change| change.map_or(VisibleFrom::Always, |t| VisibleFrom::From(at(t))))
            .collect();
        let validity = items
            .iter()
            .map(|item| Validity::of(*item, at(moment)))
            .fold(Validity::default(), Validity::and);
        for other in -1..13 {
            let alike = items.iter().all(|item| item.at(at(other)) == item.at(at(moment)));
            prop_assert_eq!(validity.holds(at(other)), alike, "{} as at {}", other, moment);
        }
    }
}

/// How often content was answered with `outcome`.
fn told(served: &Served, outcome: &str) -> usize {
    let recorded = served.metrics.recorded();
    recorded
        .iter()
        .filter(|metric| metric.name == "whisper.content.renders")
        .filter(|metric| metric.labels == [("outcome", outcome)])
        .count()
}

/// How often content was made, and reused.
fn counted(served: &Served) -> (usize, usize) {
    (told(served, "made"), told(served, "reused"))
}

/// The address of the post that the page `about` links to, and the moment it appears.
const LINK: &str = "[it](../posts/2026/hello.md)\n";

fn linking() -> Sample {
    Sample::new(BLOG, &[]).with_body(&id(ContentKind::Page, "about"), LINK)
}

#[test]
fn content_is_rendered_once_however_often_it_is_asked_for() {
    let served = linking().served();
    let about = id(ContentKind::Page, "about");
    let moment = Timestamp::MAX;
    let first = served.view(moment).rendered(&about).unwrap().unwrap();
    assert_eq!(
        first.html,
        "<a href=\"/blog/2026/12/17/hello-world/\">it</a>\n"
    );
    for _ in 1..1_000 {
        let again = served.view(moment).rendered(&about).unwrap().unwrap();
        assert!(Arc::ptr_eq(&first, &again));
    }
    assert_eq!(counted(&served), (1, 999));

    let served = linking().served();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert!(served.view(moment).rendered(&about).unwrap().is_some()));
        }
    });
    assert_eq!(counted(&served), (1, 7));
}

#[test]
fn a_linked_post_that_appears_changes_the_content_at_once() {
    let sample = linking();
    let served = sample.served();
    let about = id(ContentKind::Page, "about");
    let post = id(ContentKind::Post, "2026/hello");
    let found = sample.items.iter().find(|item| item.item.id() == post);
    let appears = found.unwrap().visible_from.instant().unwrap();
    let before = appears.checked_sub(SignedDuration::from_nanos(1)).unwrap();
    let html = |moment| {
        served
            .view(moment)
            .rendered(&about)
            .unwrap()
            .unwrap()
            .html
            .clone()
    };
    assert_eq!(html(before), "<p>it</p>\n");
    assert!(html(appears).contains("href"));
    // The clock goes back.
    assert_eq!(html(before), "<p>it</p>\n");
    assert_eq!(counted(&served), (3, 0));
    assert_eq!(html(Timestamp::MIN), "<p>it</p>\n");
    assert_eq!(counted(&served), (3, 1));
}

/// FR-021 and AD-123: what the index stores is read once its moment has come, and rendered before.
#[test]
fn stored_content_is_read_once_and_rendered_only_before_its_moment() {
    let served = site(&[
        ("content/recipes/a.md", &post("A", 2, "", "[b](b.md)\n")),
        ("content/recipes/b.md", &post("B", 4, "", "Hi\n")),
    ]);
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let recipe = id(recipes, "a");
    let counts = || ["stored", "made", "reused"].map(|outcome| told(&served, outcome));
    let html = |moment: &str| {
        let content = served.view(moment.parse().unwrap()).rendered(&recipe);
        content.unwrap().map(|content| content.html.clone())
    };
    let (hidden, before) = ("2026-01-01T00:00:00Z", "2026-01-03T00:00:00Z");
    let (appears, after) = ("2026-01-04T00:00:00Z", "2026-02-01T00:00:00Z");
    let linked = html(appears).unwrap();
    assert!(linked.contains("href=\"/recipes/b/\""), "{linked}");
    assert_eq!(counts(), [1, 0, 0]);
    assert_eq!(html(after).as_ref(), Some(&linked));
    assert_eq!(counts(), [1, 0, 1]);
    // The clock goes back: neither what is stored nor what is kept is right there.
    assert_eq!(html(before).as_deref(), Some("<p>b</p>\n"));
    assert_eq!(counts(), [1, 1, 1]);
    assert_eq!(html(hidden), None);
    assert_eq!(counts(), [1, 1, 1]);
    assert_eq!(html(after), Some(linked));
    assert_eq!(counts(), [2, 1, 1]);
}

#[test]
fn an_item_that_visitors_do_not_see_has_no_content_also_after_it_was_kept() {
    let sample = linking();
    let served = sample.served();
    let post = id(ContentKind::Post, "2026/hello");
    let found = sample.items.iter().find(|item| item.item.id() == post);
    let appears = found.unwrap().visible_from.instant().unwrap();
    let before = appears.checked_sub(SignedDuration::from_nanos(1)).unwrap();
    assert!(served.view(appears).rendered(&post).unwrap().is_some());
    assert_eq!(served.view(before).rendered(&post), Ok(None));
    assert!(served.view(appears).rendered(&post).unwrap().is_some());
    let gone = id(ContentKind::Page, "gone");
    assert_eq!(served.view(appears).rendered(&gone), Ok(None));
    assert_eq!(counted(&served), (1, 1));
}

#[test]
fn what_cannot_be_rendered_is_an_error_each_time() {
    let about = id(ContentKind::Page, "about");
    let deep = Sample::new(BLOG, &[]).with_body(&about, &">".repeat(101));
    let served = deep.served();
    for _ in 0..2 {
        let error = served.view(Timestamp::MAX).rendered(&about).unwrap_err();
        assert!(matches!(error, AnswerError::Excess(_)), "{error:?}");
        assert!(error.to_string().starts_with("an item's body "), "{error}");
    }
    // The item itself cannot be read, and then one it links to.
    let post = id(ContentKind::Post, "2026/hello");
    for unreadable in [&about, &post] {
        let store = linking().store().failing_get(unreadable.clone());
        let served = linking().served_from(&store);
        let error = served.view(Timestamp::MAX).rendered(&about).unwrap_err();
        assert!(
            matches!(error, AnswerError::Index(IndexError::Damaged { .. })),
            "{error:?}"
        );
    }
    assert_eq!(counted(&served), (0, 0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Whatever was asked for before, content is what rendering it now gives.
    #[test]
    fn kept_content_is_always_that_of_a_new_rendering(
        posts in prop::collection::vec(any::<testkit::content::GeneratedPost>(), 0..8),
        order in prop::collection::vec(any::<prop::sample::Index>(), 1..60),
    ) {
        let plain = Sample::new(BLOG, &posts);
        let ids: Vec<_> = plain.items.iter().map(|item| item.item.id()).collect();
        // Every item links to three others.
        let sample = ids.iter().enumerate().fold(plain, |sample, (place, from)| {
            let up = "../".repeat(from.to_string().matches('/').count());
            let links: String = ids
                .iter()
                .cycle()
                .skip(place + 1)
                .take(3)
                .flat_map(|to| ["[to](".to_owned(), up.clone(), to.to_string(), ")\n".to_owned()])
                .collect();
            sample.with_body(from, &links)
        });
        let served = sample.served();
        let moments = moments(&sample.items, 6);
        let asks: Vec<_> = ids.iter().flat_map(|id| moments.iter().map(move |at| (id, *at))).collect();
        for place in order {
            let (id, moment) = *place.get(&asks);
            let item = sample.items.iter().find(|item| item.item.id() == *id).unwrap();
            let expected = item.visible_from.at(moment).then(|| {
                Visitors::new(&served.index, moment)
                    .render(&FakeMarkup, SiteRules::of(&served.site), item)
                    .unwrap()
                    .unwrap()
            });
            let given = served.view(moment).rendered(id).unwrap();
            prop_assert_eq!(given.as_deref(), expected.as_ref(), "{} at {}", id, moment);
        }
    }
}
