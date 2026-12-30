//! Contract tests of `Visitors`: what visitors see in an index at a moment
//! (specs/011-publishing-states contracts/library-api.md, US1 – US4).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexStore, IndexedItem, IndexedTerm,
};
use application::visibility::{FilterError, MAX_FILTER_TERMS, Visitors};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus, Dates, Details,
    Page, Slug, TaxonomySlug, Term, TermId, TermName, TermPath, VisibleFrom, WrittenDate,
};
use domain::repository::CommitId;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use testkit::content::{
    SAMPLE_ZONE, generated_indexed_items, sample_indexed_items, sample_indexed_terms,
};
use testkit::fakes::{FakeIndex, FakeIndexStore};

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn index_of(items: &[IndexedItem]) -> FakeIndex {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([5; 20]),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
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
fn an_item_s_address_is_answered_only_while_it_is_visible() {
    let address = |text: &str| domain::address::Address::new(text.split('/')).unwrap();
    let items: Vec<IndexedItem> = sample_indexed_items()
        .into_iter()
        .map(|item| {
            let path = item.item.id().path().as_str().to_owned();
            item.with_address(Some(address(&path)))
        })
        .collect();
    let addressed = index_of(&items);
    let visitors = Visitors::new(&addressed, today());
    assert_eq!(
        visitors.address(&post("2026/same-day-a")),
        Ok(Some(address("2026/same-day-a")))
    );
    assert_eq!(visitors.address(&page("about")), Ok(Some(address("about"))));
    // A draft, a post scheduled for later, a page under a draft page, and an unknown item.
    for hidden in [
        post("draft"),
        post("2027/coming"),
        page("docs/guide"),
        post("no-such"),
    ] {
        assert_eq!(visitors.address(&hidden), Ok(None), "{hidden:?}");
    }
    // A visible item without an address.
    let unaddressed = index();
    let visitors = Visitors::new(&unaddressed, today());
    assert_eq!(visitors.address(&post("2026/same-day-a")), Ok(None));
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
                ContentKind::Page,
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
                ContentKind::Page,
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
        posts in proptest::collection::vec((0_u8..4, -48_i16..48, any::<bool>(), any::<u8>()), 0..30),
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

fn term_id(taxonomy: &str, path: &str) -> TermId {
    TermId::new(
        TaxonomySlug::new(taxonomy).unwrap(),
        TermPath::new(path).unwrap(),
    )
}

/// An index of the sample items and `terms`.
fn terms_index(terms: &[IndexedTerm]) -> FakeIndex {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([5; 20]),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: testkit::content::sample_taxonomies(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    FakeIndexStore::default()
        .with_terms_index(build, &sample_indexed_items(), terms)
        .open()
        .unwrap()
}

/// Every instant a sample item becomes visible, the nanosecond before each, and today.
fn moments() -> Vec<Timestamp> {
    sample_indexed_items()
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(|instant| [before(instant), instant])
        .chain([today()])
        .collect()
}

/// The sample items of `kind` holding `term` or a term below it, visible at `moment`: posts in
/// the order of `Visitors::posts`, pages by path.
fn reference(
    index: &FakeIndex,
    moment: Timestamp,
    term: &TermId,
    kind: ContentKind,
) -> Vec<ContentId> {
    let items = sample_indexed_items();
    let holds = |id: &ContentId| {
        items.iter().any(|item| {
            &item.item.id() == id
                && item.terms.iter().any(|held| {
                    held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())
                })
        })
    };
    let mut found: Vec<ContentId> = match kind {
        ContentKind::Post => Visitors::new(index, moment).posts(0, u64::MAX).unwrap(),
        ContentKind::Page | ContentKind::Custom(_) => items
            .iter()
            .filter(|item| item.item.kind() == kind && item.visible_from.at(moment))
            .map(|item| item.item.id())
            .collect(),
    };
    found.retain(|id| holds(id));
    if kind == ContentKind::Page {
        found.sort();
    }
    found
}

#[test]
fn a_term_is_found_by_its_path_or_by_a_slug_naming_only_it() {
    let index = terms_index(&sample_indexed_terms());
    let visitors = Visitors::new(&index, today());
    let categories = TaxonomySlug::categories();
    let found = |reference: &str| {
        visitors
            .term(&categories, reference)
            .unwrap()
            .map(|term| term.term.id().path().to_string())
    };
    assert_eq!(found("guides/rust").as_deref(), Some("guides/rust"));
    assert_eq!(found("rust").as_deref(), Some("guides/rust"));
    assert_eq!(found("async").as_deref(), Some("guides/rust/async"));
    assert_eq!(found("guides").as_deref(), Some("guides"));
    for unknown in ["nothing", "news/rust", "Not A Path", "", "a//b"] {
        assert_eq!(found(unknown), None, "{unknown}");
    }
    // A term of another taxonomy is not found.
    assert_eq!(
        visitors.term(&TaxonomySlug::tags(), "guides").unwrap(),
        None
    );
    let found = visitors.term(&TaxonomySlug::tags(), "release").unwrap();
    assert_eq!(
        found.map(|t| t.term.id().clone()),
        Some(term_id("tags", "release"))
    );
}

#[test]
fn a_slug_naming_several_terms_names_none() {
    let mut terms = sample_indexed_terms();
    let other = term_id("categories", "news/rust");
    terms.push(IndexedTerm {
        term: Term::defined(other.clone(), TermName::new("Rust news").unwrap(), None),
        posts: 0,
        pages: 0,
        custom: std::collections::BTreeMap::new(),
        address: domain::address::Address::new(["category", "news", "rust"]).unwrap(),
    });
    let index = terms_index(&terms);
    let visitors = Visitors::new(&index, today());
    let categories = TaxonomySlug::categories();
    assert_eq!(visitors.term(&categories, "rust").unwrap(), None);
    let found = visitors.term(&categories, "news/rust").unwrap();
    assert_eq!(found.map(|t| t.term.id().clone()), Some(other));
    let found = visitors.term(&categories, "guides/rust").unwrap();
    assert_eq!(
        found.map(|t| t.term.id().clone()),
        Some(term_id("categories", "guides/rust"))
    );
}

#[test]
fn a_term_counts_only_what_visitors_see() {
    let terms = sample_indexed_terms();
    let index = terms_index(&terms);
    // `hidden` is held only by a draft and a private post: it is found, holding nothing.
    let hidden = terms
        .iter()
        .find(|t| t.term.id() == &term_id("categories", "hidden"))
        .unwrap();
    assert!(hidden.posts > 0);
    for moment in moments() {
        let visitors = Visitors::new(&index, moment);
        let found = visitors
            .term(&TaxonomySlug::categories(), "hidden")
            .unwrap()
            .unwrap();
        assert_eq!((found.posts, found.pages), (0, 0));
        assert_eq!(found.term, hidden.term);
        for indexed in &terms {
            let id = indexed.term.id();
            let found = visitors
                .term(id.taxonomy(), id.path().as_str())
                .unwrap()
                .unwrap();
            let count = |kind| u64::try_from(reference(&index, moment, id, kind).len()).unwrap();
            assert_eq!(found.term, indexed.term);
            assert_eq!(found.posts, count(ContentKind::Post), "{id} at {moment}");
            assert_eq!(found.pages, count(ContentKind::Page), "{id} at {moment}");
        }
    }
}

#[test]
fn an_archive_holds_the_visible_items_of_a_term_and_those_below_it_once() {
    let terms = sample_indexed_terms();
    let index = terms_index(&terms);
    let unknown = term_id("categories", "nothing");
    for moment in moments() {
        let visitors = Visitors::new(&index, moment);
        for kind in [ContentKind::Post, ContentKind::Page] {
            assert_eq!(visitors.archive(&unknown, kind, 0, u64::MAX).unwrap(), []);
            for indexed in &terms {
                let id = indexed.term.id();
                let expected = reference(&index, moment, id, kind);
                let whole = visitors.archive(id, kind, 0, u64::MAX).unwrap();
                assert_eq!(whole, expected, "{id} {kind:?} at {moment}");
                for size in [1, 2, 3] {
                    let mut windows = Vec::new();
                    for offset in (0..=expected.len() as u64).step_by(size) {
                        windows.extend(visitors.archive(id, kind, offset, size as u64).unwrap());
                    }
                    assert_eq!(windows, expected, "{id} {kind:?} in windows of {size}");
                }
            }
        }
    }
}

#[test]
fn a_scheduled_post_joins_its_archives_at_its_instant() {
    let index = terms_index(&sample_indexed_terms());
    let coming = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.id() == post("2027/coming"))
        .unwrap();
    let instant = coming.visible_from.instant().unwrap();
    // `2027/coming` is in `guides/rust`, so in `guides` too.
    for term in [
        term_id("categories", "guides/rust"),
        term_id("categories", "guides"),
    ] {
        let archive = |moment| {
            Visitors::new(&index, moment)
                .archive(&term, ContentKind::Post, 0, u64::MAX)
                .unwrap()
        };
        assert!(!archive(before(instant)).contains(&post("2027/coming")));
        assert_eq!(archive(instant).first(), Some(&post("2027/coming")));
    }
    let hidden = term_id("categories", "hidden");
    for moment in moments() {
        let visitors = Visitors::new(&index, moment);
        assert_eq!(
            visitors
                .archive(&hidden, ContentKind::Post, 0, u64::MAX)
                .unwrap(),
            []
        );
    }
}

#[test]
fn pages_are_in_the_archives_of_a_taxonomy_that_classifies_them() {
    let index = terms_index(&sample_indexed_terms());
    let beginners = term_id("audience", "beginners");
    let visitors = Visitors::new(&index, today());
    let pages = visitors
        .archive(&beginners, ContentKind::Page, 0, u64::MAX)
        .unwrap();
    // The visible pages holding it, by path; `events/launch` is below a page not yet visible.
    let expected = reference(&index, today(), &beginners, ContentKind::Page);
    assert_eq!(pages, expected);
    assert!(pages.contains(&page("about")), "{pages:?}");
    let posts = visitors
        .archive(&beginners, ContentKind::Post, 0, u64::MAX)
        .unwrap();
    assert_eq!(posts, [post("2026/hello")]);
    let found = visitors
        .term(&TaxonomySlug::new("audience").unwrap(), "beginners")
        .unwrap()
        .unwrap();
    assert_eq!(
        (found.posts, found.pages),
        (1, u64::try_from(expected.len()).unwrap())
    );
}

/// The posts visible at `moment` holding every one of `terms` or a term below it, in the order
/// of `Visitors::posts`.
fn filter_reference(index: &FakeIndex, moment: Timestamp, terms: &[TermId]) -> Vec<ContentId> {
    let items = sample_indexed_items();
    let known = sample_indexed_terms();
    if terms.is_empty() || !terms.iter().all(|t| known.iter().any(|k| k.term.id() == t)) {
        return Vec::new();
    }
    let mut posts = Visitors::new(index, moment).posts(0, u64::MAX).unwrap();
    posts.retain(|id| {
        items.iter().any(|item| {
            &item.item.id() == id
                && terms.iter().all(|term| {
                    item.terms.iter().any(|held| {
                        held.taxonomy() == term.taxonomy() && held.path().is_within(term.path())
                    })
                })
        })
    });
    posts
}

#[test]
fn a_filter_holds_the_visible_posts_with_every_term() {
    let terms = sample_indexed_terms();
    let index = terms_index(&terms);
    let ids: Vec<TermId> = terms.iter().map(|t| t.term.id().clone()).collect();
    for moment in moments() {
        let visitors = Visitors::new(&index, moment);
        for first in &ids {
            for second in &ids {
                let pair = [first.clone(), second.clone()];
                let expected = filter_reference(&index, moment, &pair);
                assert_eq!(
                    visitors.filtered(&pair, 0, u64::MAX).unwrap(),
                    expected,
                    "{first} and {second} at {moment}"
                );
                for size in [1_usize, 2, 3] {
                    let mut windows = Vec::new();
                    for offset in (0..=expected.len()).step_by(size) {
                        let offset = u64::try_from(offset).unwrap();
                        let size = u64::try_from(size).unwrap();
                        windows.extend(visitors.filtered(&pair, offset, size).unwrap());
                    }
                    assert_eq!(
                        windows, expected,
                        "{first} and {second} in windows of {size}"
                    );
                }
            }
        }
    }
    // A category counts the posts of the categories below it, and a filter of one term is its
    // archive of posts.
    let visitors = Visitors::new(&index, today());
    let guides = term_id("categories", "guides");
    let release = term_id("tags", "release");
    let found = visitors
        .filtered(&[guides.clone(), release.clone()], 0, u64::MAX)
        .unwrap();
    assert!(found.contains(&post("2026/same-day-a")), "{found:?}");
    assert!(found.contains(&post("2026/hello")), "{found:?}");
    assert_eq!(
        visitors
            .filtered(std::slice::from_ref(&guides), 0, u64::MAX)
            .unwrap(),
        visitors
            .archive(&guides, ContentKind::Post, 0, u64::MAX)
            .unwrap()
    );
}

#[test]
fn a_filter_of_no_terms_or_an_unknown_term_holds_nothing() {
    let index = terms_index(&sample_indexed_terms());
    let visitors = Visitors::new(&index, today());
    assert_eq!(visitors.filtered(&[], 0, u64::MAX).unwrap(), []);
    let unknown = [term_id("tags", "release"), term_id("tags", "nothing")];
    assert_eq!(visitors.filtered(&unknown, 0, u64::MAX).unwrap(), []);
    // The private and draft posts hold `hidden`: no filter tells they exist.
    let hidden = [term_id("categories", "hidden")];
    for moment in moments() {
        assert_eq!(
            Visitors::new(&index, moment)
                .filtered(&hidden, 0, u64::MAX)
                .unwrap(),
            []
        );
    }
}

#[test]
fn a_filter_names_at_most_8_terms() {
    let index = terms_index(&sample_indexed_terms());
    let visitors = Visitors::new(&index, today());
    let release = term_id("tags", "release");
    let eight = vec![release.clone(); MAX_FILTER_TERMS];
    assert_eq!(
        visitors.filtered(&eight, 0, u64::MAX).unwrap(),
        visitors
            .filtered(std::slice::from_ref(&release), 0, u64::MAX)
            .unwrap()
    );
    let nine = vec![release; MAX_FILTER_TERMS + 1];
    let refused = visitors.filtered(&nine, 0, u64::MAX).unwrap_err();
    assert_eq!(refused, FilterError::TooManyTerms { max: 8, found: 9 });
    assert!(refused.to_string().contains("at most 8"), "{refused}");
}

#[test]
fn an_item_s_terms_are_answered_only_while_visitors_see_it() {
    let index = terms_index(&sample_indexed_terms());
    let items = sample_indexed_items();
    for moment in moments() {
        let visitors = Visitors::new(&index, moment);
        for item in &items {
            let expected = item.visible_from.at(moment).then(|| item.terms.clone());
            assert_eq!(visitors.item_terms(&item.item.id()).unwrap(), expected);
        }
        assert_eq!(visitors.item_terms(&post("nothing")).unwrap(), None);
    }
    let hello = Visitors::new(&index, today())
        .item_terms(&post("2026/hello"))
        .unwrap()
        .unwrap();
    assert!(
        hello.contains(&term_id("categories", "guides/rust")),
        "{hello:?}"
    );
    assert_eq!(
        Visitors::new(&index, today())
            .item_terms(&post("draft"))
            .unwrap(),
        None
    );
}

// ---- Custom kinds (specs/013-custom-content-types US3, T033) ----

fn recipes() -> ContentKind {
    ContentKind::Custom(domain::content::TypeSlug::new("recipes").unwrap())
}

fn docs() -> ContentKind {
    ContentKind::Custom(domain::content::TypeSlug::new("docs").unwrap())
}

/// The sample custom items, the recipes of `sample_field_items` with their fields.
fn custom_items() -> Vec<IndexedItem> {
    let with_fields = testkit::content::sample_field_items();
    testkit::content::sample_custom_items()
        .into_iter()
        .map(|indexed| {
            match with_fields
                .iter()
                .find(|item| item.id() == indexed.item.id())
            {
                Some(item) => IndexedItem {
                    item: item.clone(),
                    ..indexed
                },
                None => indexed,
            }
        })
        .collect()
}

/// The terms of the samples, each counting the recipes holding it.
fn custom_terms() -> Vec<IndexedTerm> {
    let items = custom_items();
    sample_indexed_terms()
        .into_iter()
        .map(|indexed| {
            let held = items
                .iter()
                .filter(|item| {
                    item.item.kind() == recipes() && item.terms.contains(indexed.term.id())
                })
                .count();
            let slug = domain::content::TypeSlug::new("recipes").unwrap();
            IndexedTerm {
                custom: [(slug, u64::try_from(held).unwrap())].into_iter().collect(),
                ..indexed
            }
        })
        .collect()
}

/// An index of the sample posts, pages, and custom items, with their types and fields.
fn typed_index() -> FakeIndex {
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([5; 20]),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: testkit::content::sample_taxonomies(),
        types: testkit::content::sample_field_types(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    let items: Vec<IndexedItem> = sample_indexed_items()
        .into_iter()
        .chain(custom_items())
        .collect();
    FakeIndexStore::default()
        .with_terms_index(build, &items, &custom_terms())
        .open()
        .unwrap()
}

/// Every instant a custom item becomes visible, the nanosecond before each, and today.
fn custom_moments() -> Vec<Timestamp> {
    custom_items()
        .iter()
        .filter_map(|item| item.visible_from.instant())
        .flat_map(|instant| [before(instant), instant])
        .chain([today(), Timestamp::UNIX_EPOCH])
        .collect()
}

/// `whole`, read in windows of `size` from `read`.
fn windows(size: u64, read: impl Fn(u64, u64) -> Vec<ContentId>) -> Vec<ContentId> {
    let mut paged = Vec::new();
    let mut offset = 0;
    loop {
        let got = read(offset, size);
        assert!(u64::try_from(got.len()).unwrap() <= size);
        if got.is_empty() {
            return paged;
        }
        paged.extend(got);
        offset += size;
    }
}

#[test]
fn a_dated_custom_kind_lists_its_sticky_items_first_then_newest_first() {
    let index = typed_index();
    let items = custom_items();
    for moment in custom_moments() {
        let visitors = Visitors::new(&index, moment);
        let mut expected: Vec<_> = items
            .iter()
            .filter_map(|item| match &item.item {
                ContentItem::Post(post)
                    if item.visible_from.at(moment) && item.item.kind() == recipes() =>
                {
                    Some((
                        !post.sticky(),
                        std::cmp::Reverse(item.visible_from),
                        item.item.id(),
                    ))
                }
                _ => None,
            })
            .collect();
        expected.sort();
        let expected: Vec<ContentId> = expected.into_iter().map(|(_, _, id)| id).collect();
        assert_eq!(
            visitors.items(recipes(), 0, u64::MAX),
            Ok(expected.clone()),
            "{moment}"
        );
        for size in [1, 2, 3] {
            let paged = windows(size, |offset, limit| {
                visitors.items(recipes(), offset, limit).unwrap()
            });
            assert_eq!(paged, expected, "{moment} in windows of {size}");
        }
        // Posts are listed as before, and an undeclared kind has nothing.
        assert_eq!(
            visitors.items(ContentKind::Post, 0, u64::MAX),
            visitors.latest_posts(0, u64::MAX)
        );
        let events = ContentKind::Custom(domain::content::TypeSlug::new("events").unwrap());
        assert_eq!(visitors.items(events, 0, u64::MAX), Ok(Vec::new()));
    }
}

#[test]
fn a_hierarchical_custom_kind_lists_each_item_before_its_children() {
    let index = typed_index();
    let items = custom_items();
    for moment in custom_moments() {
        let visitors = Visitors::new(&index, moment);
        let listed = visitors.items(docs(), 0, u64::MAX).unwrap();
        let mut visible: Vec<ContentId> = items
            .iter()
            .filter(|item| item.item.kind() == docs() && item.visible_from.at(moment))
            .map(|item| item.item.id())
            .collect();
        let mut sorted = listed.clone();
        sorted.sort();
        visible.sort();
        assert_eq!(sorted, visible, "every visible doc once at {moment}");
        for (at, id) in listed.iter().enumerate() {
            let parent =
                items
                    .iter()
                    .find(|item| &item.item.id() == id)
                    .and_then(|item| match &item.item {
                        ContentItem::Page(page) => page.parent().cloned(),
                        ContentItem::Post(_) => None,
                    });
            if let Some(parent) = parent {
                let parent = ContentId::new(docs(), parent);
                assert!(
                    listed.get(..at).unwrap().contains(&parent),
                    "{id} after {parent}"
                );
            }
        }
        // The same shape as pages, which the docs copy.
        let page_paths: Vec<ContentPath> = visitors
            .items(ContentKind::Page, 0, u64::MAX)
            .unwrap()
            .into_iter()
            .map(|id| id.path().clone())
            .collect();
        let doc_paths: Vec<ContentPath> = listed.iter().map(|id| id.path().clone()).collect();
        assert_eq!(doc_paths, page_paths);
        for size in [1, 2, 3] {
            let paged = windows(size, |offset, limit| {
                visitors.items(docs(), offset, limit).unwrap()
            });
            assert_eq!(paged, listed, "{moment} in windows of {size}");
        }
    }
}

#[test]
fn a_custom_item_is_found_by_its_slug_only_while_visible() {
    let index = typed_index();
    for item in custom_items() {
        let parent = match &item.item {
            ContentItem::Page(page) => page.parent().cloned(),
            ContentItem::Post(_) => None,
        };
        let slug = item.item.details().slug.clone();
        for moment in custom_moments() {
            let visitors = Visitors::new(&index, moment);
            let found = visitors
                .item_by_slug(item.item.kind(), parent.as_ref(), &slug)
                .unwrap();
            let expected = item.visible_from.at(moment).then(|| item.item.id());
            assert_eq!(
                found.map(|f| f.item.id()),
                expected,
                "{:?} at {moment}",
                item.item.id()
            );
        }
    }
}

#[test]
fn fields_are_answered_with_their_defaults_only_while_visible() {
    use domain::content::{FieldName, FieldValue};
    let index = typed_index();
    let cuisine = FieldName::new("cuisine").unwrap();
    for item in custom_items()
        .into_iter()
        .filter(|item| item.item.kind() == recipes())
    {
        for moment in custom_moments() {
            let visitors = Visitors::new(&index, moment);
            let fields = visitors.fields(&item.item.id()).unwrap();
            if !item.visible_from.at(moment) {
                assert_eq!(fields, None);
                continue;
            }
            let fields = fields.unwrap();
            let given = &item.item.details().fields;
            for (name, value) in given.iter() {
                assert_eq!(fields.get(name), Some(value));
            }
            // `cuisine` defaults to `thai`; a recipe that gives it keeps its own.
            let expected = given
                .get(&cuisine)
                .cloned()
                .unwrap_or_else(|| FieldValue::Choice("thai".to_owned()));
            assert_eq!(fields.get(&cuisine), Some(&expected));
        }
    }
    let visitors = Visitors::new(&index, today());
    assert_eq!(visitors.fields(&post("nowhere")), Ok(None));
    // A post has no `cuisine`: the defaults are its own kind's.
    let hello = visitors.fields(&post("2026/hello")).unwrap().unwrap();
    assert_eq!(hello.get(&cuisine), None);
}

/// An index whose build does not declare the type of an item it holds has no defaults for it.
#[test]
fn fields_of_a_type_that_is_not_declared_are_those_given() {
    let items: Vec<_> = custom_items()
        .into_iter()
        .filter(|item| item.item.kind() == recipes())
        .collect();
    let undeclared = IndexBuild {
        types: domain::content::ContentTypes::default(),
        ..typed_index().build().clone()
    };
    let store = FakeIndexStore::default().with_index(undeclared, &items);
    let index = store.open().unwrap();
    for item in &items {
        for moment in custom_moments() {
            let fields = Visitors::new(&index, moment).fields(&item.item.id());
            let given = item.item.details().fields.clone();
            let expected = item.visible_from.at(moment).then_some(given);
            assert_eq!(fields, Ok(expected));
        }
    }
}

#[test]
fn custom_items_are_in_their_archives_and_counted_only_while_visible() {
    let index = typed_index();
    let items = custom_items();
    let slug = domain::content::TypeSlug::new("recipes").unwrap();
    for moment in custom_moments() {
        let visitors = Visitors::new(&index, moment);
        for indexed in custom_terms() {
            let id = indexed.term.id();
            let mut expected = index
                .visible(moment, recipes(), domain::content::Sticky::Any, 0, u64::MAX)
                .unwrap();
            expected.retain(|item| {
                items.iter().any(|held| {
                    &held.item.id() == item
                        && held
                            .terms
                            .iter()
                            .any(|t| t.taxonomy() == id.taxonomy() && t.path().is_within(id.path()))
                })
            });
            assert_eq!(
                visitors.archive(id, recipes(), 0, u64::MAX).unwrap(),
                expected,
                "{id} at {moment}"
            );
            let found = visitors
                .term(id.taxonomy(), id.path().as_str())
                .unwrap()
                .unwrap();
            assert_eq!(
                found.custom.get(&slug).copied(),
                Some(u64::try_from(expected.len()).unwrap()),
                "{id} at {moment}"
            );
        }
    }
}
