//! Contract tests of `list_content` (specs/011-publishing-states contracts/library-api.md, US5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexedItem};
use application::visibility::{ContentListing, ListError, ListedItem, list_content};
use domain::configuration::TimeZoneName;
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus, Page, WrittenDate,
};
use domain::repository::CommitId;
use jiff::Timestamp;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::FakeIndexStore;

const COMMIT: [u8; 20] = [5; 20];

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

fn build(schema_version: u32) -> IndexBuild {
    IndexBuild {
        schema_version,
        commit: CommitId::from_bytes(COMMIT),
        zone: zone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
    }
}

fn store_of(items: &[IndexedItem]) -> FakeIndexStore {
    FakeIndexStore::default().with_index(build(INDEX_SCHEMA_VERSION), items)
}

fn at(text: &str) -> Timestamp {
    let written = WrittenDate::parse(text).unwrap();
    ContentDate::new(written, &zone()).unwrap().instant()
}

fn list(store: &FakeIndexStore, moment: Timestamp) -> Result<ContentListing, ListError> {
    list_content(store, &CommitId::from_bytes(COMMIT), &zone(), moment)
}

fn id(kind: ContentKind, path: &str) -> ContentId {
    ContentId::new(kind, ContentPath::new(path).unwrap())
}

/// The path and visibility of each listed item, in order.
fn shown(items: &[ListedItem]) -> Vec<(&str, bool)> {
    items
        .iter()
        .map(|item| (item.id.path().as_str(), item.visible))
        .collect()
}

#[test]
fn every_item_is_listed_with_its_status_and_visibility_at_the_moment() {
    let moment = at("2026-12-17T12:00:00Z");
    let listing = list(&store_of(&sample_indexed_items()), moment).unwrap();
    assert_eq!(listing.commit, CommitId::from_bytes(COMMIT));
    assert_eq!(listing.moment, moment);
    // Every post, newest first as administration lists them.
    assert_eq!(
        shown(&listing.posts),
        [
            ("2027/coming", false),
            ("2027/soon", false),
            ("2026/hello", true),
            ("2026/same-day-a", true),
            ("2026/same-day-b", true),
            ("2026/notes", false),
            ("draft", false),
            ("undated-a", false),
            ("undated-z", false),
        ]
    );
    // Every page, depth first, each page's children by slug.
    assert_eq!(
        shown(&listing.pages),
        [
            ("about", true),
            ("about/team", false),
            ("docs", false),
            ("docs/guide", false),
            ("docs/guide/start", false),
            ("events", false),
            ("events/launch", false),
            ("news", true),
            ("news/archive", true),
        ]
    );
    assert_eq!(listing.next_change, Some(at("2027-01-15")));
    let hello = listing.posts.get(2).unwrap();
    assert_eq!(
        hello,
        &ListedItem {
            id: id(ContentKind::Post, "2026/hello"),
            status: ContentStatus::Published,
            date: Some(WrittenDate::parse("2026-12-17T09:30:00.5+05:45").unwrap()),
            sticky: true,
            visible: true,
        }
    );
    let notes = listing.posts.get(5).unwrap();
    assert_eq!(
        (notes.status, notes.sticky),
        (ContentStatus::Private, false)
    );
    let about = listing.pages.first().unwrap();
    assert_eq!(
        (about.status, about.date, about.sticky),
        (ContentStatus::Published, None, false)
    );
}

#[test]
fn a_listing_changes_only_at_the_next_change() {
    let store = store_of(&sample_indexed_items());
    let soon = at("2027-01-15");
    let before = list(&store, soon - jiff::SignedDuration::from_nanos(1)).unwrap();
    let after = list(&store, soon).unwrap();
    let visible = |listing: &ContentListing, path: &str| {
        listing
            .posts
            .iter()
            .find(|item| item.id.path().as_str() == path)
            .unwrap()
            .visible
    };
    assert!(!visible(&before, "2027/soon"));
    assert!(visible(&after, "2027/soon"));
    assert_eq!(before.next_change, Some(soon));
    assert_eq!(list(&store, at("2027-03-01")).unwrap().next_change, None);
}

#[test]
fn an_index_of_another_commit_or_time_zone_is_refused() {
    let store = store_of(&sample_indexed_items());
    let other = CommitId::from_bytes([6; 20]);
    let refused = list_content(&store, &other, &zone(), Timestamp::UNIX_EPOCH).unwrap_err();
    assert_eq!(
        refused,
        ListError::OtherCommit {
            index: CommitId::from_bytes(COMMIT),
            checked_out: other,
        }
    );
    assert_eq!(refused.kind(), "other_commit");
    assert_eq!(
        refused.to_string(),
        "the content index was built from commit 050505050505, but 060606060606 is checked out; \
         run `whisper rebuild-index`, then try again"
    );
    let utc = TimeZoneName::utc();
    let refused = list_content(
        &store,
        &CommitId::from_bytes(COMMIT),
        &utc,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap_err();
    assert_eq!(
        refused,
        ListError::OtherTimeZone {
            index: zone(),
            site: utc,
        }
    );
    assert_eq!(refused.kind(), "other_time_zone");
    assert_eq!(
        refused.to_string(),
        "the content index was built with the time zone Europe/London, but the site's is UTC; \
         run `whisper rebuild-index`, then try again"
    );
}

#[test]
fn a_missing_stale_damaged_or_held_index_is_refused() {
    let items = sample_indexed_items();
    let stale = FakeIndexStore::default().with_index(build(1), &items);
    for (store, kind) in [
        (FakeIndexStore::default(), "no_index"),
        (stale, "stale_index"),
        (store_of(&items).damaged(), "damaged_index"),
        (store_of(&items).held_by_another_process(), "in_use"),
    ] {
        let refused = list(&store, Timestamp::UNIX_EPOCH).unwrap_err();
        assert!(matches!(refused, ListError::Index(_)), "{refused:?}");
        assert_eq!(refused.kind(), kind);
        assert!(refused.to_string().contains("content index"), "{refused}");
    }
    let unwritable = ListError::from(IndexError::Unwritable {
        path: "index".into(),
        reason: "denied".to_owned(),
    });
    assert_eq!(unwritable.kind(), "io");
}

#[test]
fn pages_that_no_top_page_leads_to_are_not_listed() {
    let about = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.id() == id(ContentKind::Page, "about"))
        .unwrap();
    let page = |at: &str, parent: &str| {
        IndexedItem::new(
            ContentItem::Page(
                Page::new(
                    ContentPath::new(at).unwrap(),
                    about.item.details().clone(),
                    Some(ContentPath::new(parent).unwrap()),
                )
                .unwrap(),
            ),
            String::new(),
        )
    };
    // A damaged index: `a` and `b` are each other's parent.
    let looped = [page("a", "b"), page("b", "a"), about.clone()];
    let listing = list(&store_of(&looped), Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(shown(&listing.pages), [("about", true)]);
}
