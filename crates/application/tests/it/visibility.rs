//! Contract tests of `Visitors`: what visitors see in an index at a moment
//! (specs/011-publishing-states contracts/library-api.md, US1 – US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem};
use application::visibility::Visitors;
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus, Dates, Details,
    Page, Slug, VisibleFrom, WrittenDate,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::content::{SAMPLE_ZONE, generated_indexed_items, sample_indexed_items};
use testkit::fakes::{FakeIndex, FakeIndexStore};

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn index_of(items: &[IndexedItem]) -> FakeIndex {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        commit: CommitId::from_bytes([5; 20]),
        zone: zone(),
        posts: 0,
        pages: 0,
    };
    FakeIndexStore::default()
        .with_index(build, items)
        .open()
        .unwrap()
}

fn index() -> FakeIndex {
    index_of(&sample_indexed_items())
}

/// The instant `text` means in the sample zone.
fn at(text: &str) -> Timestamp {
    let written = WrittenDate::parse(text).unwrap();
    ContentDate::new(written, &zone()).unwrap().instant()
}

fn before(instant: Timestamp) -> Timestamp {
    instant - SignedDuration::from_nanos(1)
}

/// A moment when the sample posts `2026/hello`, `2026/same-day-a`, and `2026/same-day-b` are
/// published and the scheduled ones are not yet.
fn today() -> Timestamp {
    at("2026-12-17T12:00:00Z")
}

fn path(text: &str) -> ContentPath {
    ContentPath::new(text).unwrap()
}

fn post(text: &str) -> ContentId {
    ContentId::new(ContentKind::Post, path(text))
}

fn page(text: &str) -> ContentId {
    ContentId::new(ContentKind::Page, path(text))
}

fn slug(text: &str) -> Slug {
    Slug::new(text).unwrap()
}

fn found(item: Option<IndexedItem>) -> Option<ContentId> {
    item.map(|item| item.item.id())
}

// US1: published content is listed; drafts are not.

#[test]
fn posts_are_the_visible_ones_newest_first() {
    let index = index();
    let visitors = Visitors::new(&index, today());
    assert_eq!(visitors.moment(), today());
    let visible = vec![
        post("2026/hello"),
        post("2026/same-day-a"),
        post("2026/same-day-b"),
    ];
    assert_eq!(visitors.posts(0, u64::MAX), Ok(visible.clone()));
    assert_eq!(
        visitors.posts(1, 1),
        Ok(visible.get(1..2).unwrap().to_vec())
    );
    assert_eq!(visitors.posts(3, 10), Ok(Vec::new()));
}

#[test]
fn a_hidden_post_is_answered_exactly_as_an_unknown_slug() {
    let index = index();
    let visitors = Visitors::new(&index, today());
    let unknown = visitors.post_by_slug(&slug("no-such-post"));
    assert_eq!(unknown, Ok(None));
    // A draft, a private post, and a post scheduled for later.
    for hidden in ["draft", "notes", "coming", "soon", "undated-a"] {
        assert_eq!(visitors.post_by_slug(&slug(hidden)), unknown, "{hidden}");
    }
    assert_eq!(
        visitors.post_by_slug(&slug("same-day-a")).map(found),
        Ok(Some(post("2026/same-day-a")))
    );
}

#[test]
fn pages_under_a_hidden_page_are_hidden_from_lookup_and_children() {
    let index = index();
    let visitors = Visitors::new(&index, today());
    assert_eq!(
        visitors.children(None),
        Ok(vec![page("about"), page("news")])
    );
    assert_eq!(visitors.children(Some(&path("about"))), Ok(Vec::new()));
    assert_eq!(visitors.children(Some(&path("docs"))), Ok(Vec::new()));
    assert_eq!(
        visitors.children(Some(&path("news"))),
        Ok(vec![page("news/archive")])
    );
    let unknown = visitors.page_by_slug(None, &slug("no-such-page"));
    assert_eq!(unknown, Ok(None));
    // Published pages under the draft page `docs`, and the draft page `about/team`.
    assert_eq!(
        visitors.page_by_slug(Some(&path("docs")), &slug("guide")),
        unknown
    );
    assert_eq!(
        visitors.page_by_slug(Some(&path("docs/guide")), &slug("start")),
        unknown
    );
    assert_eq!(visitors.page_by_slug(None, &slug("docs")), unknown);
    assert_eq!(
        visitors.page_by_slug(Some(&path("about")), &slug("équipe")),
        unknown
    );
    assert_eq!(
        visitors.page_by_slug(None, &slug("about")).map(found),
        Ok(Some(page("about")))
    );
    assert_eq!(
        visitors
            .page_by_slug(Some(&path("news")), &slug("archive"))
            .map(found),
        Ok(Some(page("news/archive")))
    );
}

#[test]
fn every_item_is_still_there_for_administration() {
    let index = index();
    for item in sample_indexed_items() {
        assert_eq!(index.get(&item.item.id()), Ok(Some(item)));
    }
}

// US2: scheduled content appears at its instant.

#[test]
fn a_scheduled_post_appears_at_its_instant_and_not_a_nanosecond_before() {
    let index = index();
    let coming = at("2027-02-01T08:00:00Z");
    let earlier = Visitors::new(&index, before(coming));
    assert_eq!(earlier.post_by_slug(&slug("coming")), Ok(None));
    assert_eq!(
        earlier.posts(0, u64::MAX),
        Ok(vec![
            post("2027/soon"),
            post("2026/hello"),
            post("2026/same-day-a"),
            post("2026/same-day-b"),
        ])
    );
    for moment in [coming, coming + SignedDuration::from_hours(1)] {
        let visitors = Visitors::new(&index, moment);
        assert_eq!(
            visitors.post_by_slug(&slug("coming")).map(found),
            Ok(Some(post("2027/coming")))
        );
        assert_eq!(
            visitors.posts(0, 1),
            Ok(vec![post("2027/coming")]),
            "newest first"
        );
    }
}

#[test]
fn a_future_dated_published_post_is_held_until_its_date() {
    let index = index();
    let hello = at("2026-12-17T09:30:00.5+05:45");
    assert_eq!(
        Visitors::new(&index, before(hello)).post_by_slug(&slug("hello-world")),
        Ok(None)
    );
    assert_eq!(
        Visitors::new(&index, hello)
            .post_by_slug(&slug("hello-world"))
            .map(found),
        Ok(Some(post("2026/hello")))
    );
}

#[test]
fn items_of_one_instant_appear_together() {
    let index = index();
    let day = at("2026-03-01");
    assert_eq!(
        Visitors::new(&index, before(day)).posts(0, u64::MAX),
        Ok(Vec::new())
    );
    assert_eq!(
        Visitors::new(&index, day).posts(0, u64::MAX),
        Ok(vec![post("2026/same-day-a"), post("2026/same-day-b")])
    );
    // A page scheduled before its parent appears with it.
    let events = at("2027-03-01");
    let earlier = Visitors::new(&index, before(events));
    assert_eq!(earlier.page_by_slug(None, &slug("events")), Ok(None));
    assert_eq!(
        earlier.page_by_slug(Some(&path("events")), &slug("launch")),
        Ok(None)
    );
    let then = Visitors::new(&index, events);
    assert_eq!(
        then.children(Some(&path("events"))),
        Ok(vec![page("events/launch")])
    );
    assert_eq!(
        then.children(None),
        Ok(vec![page("about"), page("events"), page("news")])
    );
}

#[test]
fn the_next_change_is_the_earliest_later_instant() {
    let index = index();
    let next = |moment| Visitors::new(&index, moment).next_change();
    let soon = at("2027-01-15");
    assert_eq!(next(today()), Ok(Some(soon)));
    assert_eq!(next(before(soon)), Ok(Some(soon)));
    assert_eq!(next(soon), Ok(Some(at("2027-02-01T08:00:00Z"))));
    assert_eq!(
        next(before(at("2026-01-01T12:00:00Z"))),
        Ok(Some(at("2026-01-01T12:00:00Z")))
    );
    assert_eq!(next(at("2027-03-01")), Ok(None));
}

proptest! {
    #[test]
    fn the_same_moment_always_gives_the_same_answers(seconds in 1_700_000_000_i64..1_900_000_000) {
        let index = index();
        let moment = Timestamp::from_second(seconds).unwrap();
        let answers = || {
            let visitors = Visitors::new(&index, moment);
            (
                visitors.latest_posts(0, u64::MAX),
                visitors.posts(0, u64::MAX),
                visitors.children(None),
                visitors.children(Some(&path("news"))),
                visitors.next_change(),
            )
        };
        prop_assert_eq!(answers(), answers());
    }
}

// US3: private content is never shown to visitors.

/// The samples with a private page `staff` and a published page `staff/rota` under it.
fn with_private_pages() -> Vec<IndexedItem> {
    let details = |slug: &str, status| {
        let about = sample_indexed_items()
            .into_iter()
            .find(|item| item.item.id() == page("about"))
            .unwrap();
        let date = ContentDate::new(WrittenDate::parse("2026-01-01").unwrap(), &zone()).unwrap();
        Details {
            slug: Slug::new(slug).unwrap(),
            status,
            dates: Dates::new(Some(date), None).unwrap(),
            ..about.item.details().clone()
        }
    };
    let staff = IndexedItem::new(
        ContentItem::Page(
            Page::new(
                path("staff"),
                details("staff", ContentStatus::Private),
                None,
            )
            .unwrap(),
        ),
        String::new(),
    );
    let rota = IndexedItem::new(
        ContentItem::Page(
            Page::new(
                path("staff/rota"),
                details("rota", ContentStatus::Published),
                Some(path("staff")),
            )
            .unwrap(),
        ),
        String::new(),
    )
    .below(staff.visible_from);
    let mut items = sample_indexed_items();
    items.extend([staff, rota]);
    items
}

#[test]
fn private_items_are_in_no_answer_at_any_moment() {
    let items = with_private_pages();
    let index = index_of(&items);
    let rota = items
        .iter()
        .find(|item| item.item.id() == page("staff/rota"))
        .unwrap();
    assert_eq!(rota.visible_from, VisibleFrom::Never);
    let mut moments: Vec<Timestamp> = items
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .collect();
    moments.extend([Timestamp::MIN, Timestamp::MAX, at("2026-02-01")]);
    for moment in moments {
        let visitors = Visitors::new(&index, moment);
        assert_eq!(visitors.post_by_slug(&slug("notes")), Ok(None));
        assert_eq!(visitors.page_by_slug(None, &slug("staff")), Ok(None));
        assert_eq!(
            visitors.page_by_slug(Some(&path("staff")), &slug("rota")),
            Ok(None)
        );
        assert!(
            !visitors
                .posts(0, u64::MAX)
                .unwrap()
                .contains(&post("2026/notes"))
        );
        assert!(
            !visitors
                .latest_posts(0, u64::MAX)
                .unwrap()
                .contains(&post("2026/notes"))
        );
        assert!(!visitors.children(None).unwrap().contains(&page("staff")));
        assert_eq!(visitors.children(Some(&path("staff"))), Ok(Vec::new()));
        // Nothing private ever becomes visible, so no next change is its instant.
        assert_ne!(visitors.next_change(), Ok(Some(at("2026-02-01"))));
        assert_ne!(visitors.next_change(), Ok(Some(at("2026-01-01"))));
    }
}

// US4: sticky posts come first in the latest posts.

#[test]
fn the_latest_posts_put_visible_sticky_posts_first() {
    let index = index();
    let visitors = Visitors::new(&index, today());
    // `2026/hello` and `2026/same-day-b` are sticky; the sticky draft `undated-a` and the
    // sticky post `2027/coming`, scheduled for later, are not listed.
    let latest = vec![
        post("2026/hello"),
        post("2026/same-day-b"),
        post("2026/same-day-a"),
    ];
    assert_eq!(visitors.latest_posts(0, u64::MAX), Ok(latest.clone()));
    assert_eq!(
        visitors.latest_posts(1, 2),
        Ok(latest.get(1..).unwrap().to_vec())
    );
    assert_eq!(
        visitors.latest_posts(2, 5),
        Ok(latest.get(2..).unwrap().to_vec())
    );
    assert_eq!(visitors.latest_posts(0, 0), Ok(Vec::new()));
    assert_eq!(visitors.latest_posts(u64::MAX, u64::MAX), Ok(Vec::new()));
    // Plain date order keeps `2026/same-day-a` before `2026/same-day-b`.
    assert_eq!(
        visitors.posts(0, u64::MAX),
        Ok(vec![
            post("2026/hello"),
            post("2026/same-day-a"),
            post("2026/same-day-b"),
        ])
    );
    let later = Visitors::new(&index, at("2027-02-01T08:00:00Z"));
    assert_eq!(
        later.latest_posts(0, u64::MAX),
        Ok(vec![
            post("2027/coming"),
            post("2026/hello"),
            post("2026/same-day-b"),
            post("2027/soon"),
            post("2026/same-day-a"),
        ])
    );
}

/// The visible posts of `items` at `moment`, sticky ones first, each part newest first.
fn sticky_first(items: &[IndexedItem], moment: Timestamp) -> Vec<ContentId> {
    let mut posts: Vec<_> = items
        .iter()
        .filter_map(|item| match &item.item {
            ContentItem::Post(post) if item.visible_from.at(moment) => Some((
                !post.sticky(),
                std::cmp::Reverse(item.visible_from),
                item.item.id(),
            )),
            _ => None,
        })
        .collect();
    posts.sort();
    posts.into_iter().map(|(_, _, id)| id).collect()
}

proptest! {
    #[test]
    fn consecutive_windows_give_every_post_once_in_sticky_first_order(
        posts in proptest::collection::vec((0_u8..4, -48_i16..48, any::<bool>()), 0..30),
        hours in -60_i64..60,
        window in 1_u64..7,
    ) {
        let items = generated_indexed_items(&posts);
        let index = index_of(&items);
        let moment = Timestamp::from_second(1_780_272_000 + hours * 3_600).unwrap();
        let visitors = Visitors::new(&index, moment);
        let expected = sticky_first(&items, moment);
        prop_assert_eq!(visitors.latest_posts(0, u64::MAX), Ok(expected.clone()));
        let mut paged = Vec::new();
        let mut offset = 0;
        loop {
            let got = visitors.latest_posts(offset, window).unwrap();
            prop_assert!(u64::try_from(got.len()).unwrap() <= window);
            if got.is_empty() {
                break;
            }
            paged.extend(got);
            offset += window;
        }
        prop_assert_eq!(paged, expected);
    }
}
