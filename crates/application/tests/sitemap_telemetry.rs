//! What a writing of the sitemap records (specs/038-sitemaps-discovery contracts/http.md): in a binary of
//! its own, as it captures the telemetry of its thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::discovery::KeptSitemap;
use application::index::IndexStore as _;
use domain::configuration::Fingerprint;
use domain::discovery::NotAdded;
use jiff::SignedDuration;
use testkit::fakes::{FakeFilter, FakeFilters, FakeIndexStore};
use testkit::telemetry::{Captured, capture};

#[expect(dead_code, reason = "this test uses only part of the sites")]
#[path = "it/support/history.rs"]
mod history;

use history::{History, SITE, published, settings};

/// What is recorded when the sitemap of `store` is kept twice, two days apart.
fn recorded(store: &FakeIndexStore, filters: &FakeFilters, now: jiff::Timestamp) -> Captured {
    let index = store.open().unwrap();
    let site = settings(SITE);
    let ((), captured) = capture(|metrics| {
        let mut kept = KeptSitemap::new(store.clone(), metrics);
        let key = Fingerprint::of(b"a site");
        let mut keep = |now| kept.keep((&index, &site), filters, key, now, &|| true);
        keep(now);
        keep(now + SignedDuration::from_hours(48));
    });
    captured
}

/// What each span and event `captured` has under `name`.
fn reasons(captured: &Captured) -> Vec<String> {
    let spans = captured.spans.iter();
    let spans = spans.filter(|span| span.name == "whisper.sitemap.write");
    spans
        .filter_map(|span| span.fields.get("reason").cloned())
        .collect()
}

/// How often the log has `text`.
fn said(captured: &Captured, text: &str) -> usize {
    let events = captured.events.iter();
    events.filter(|event| event.message.contains(text)).count()
}

#[test]
fn a_writing_says_why_and_how_much_and_never_an_address() {
    let now: jiff::Timestamp = "2026-07-01T00:00:00Z".parse().unwrap();
    let later = published("", "x\n").replacen("+++\n", "+++\ndate = 2026-07-02T00:00:00Z\n", 1);
    // Each is below the one before, and the last addresses are longer than a sitemap may have.
    let slug = |level: usize| format!("secret{}{level}", "é".repeat(60));
    let mut files: Vec<_> = (0..10)
        .map(|level: usize| {
            let parent = level.checked_sub(1).map(slug);
            let parent = parent.map_or_default(|parent| format!("parent = \"{parent}\""));
            let path = format!("content/pages/{}.md", slug(level));
            (path, published(&parent, "x\n"))
        })
        .collect();
    files.push(("site.toml".to_owned(), SITE.to_owned()));
    files.push(("content/posts/secret-post.md".to_owned(), later));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let store = || History::of(&[&files]).index(SITE).0;

    let captured = recorded(&store(), &FakeFilters::default(), now);
    assert_eq!(reasons(&captured), ["none", "moment"]);
    for span in captured
        .spans
        .iter()
        .filter(|span| span.fields.contains_key("reason"))
    {
        assert_eq!(
            span.fields.get("outcome").map(String::as_str),
            Some("stored")
        );
        assert_eq!(span.fields.get("files").map(String::as_str), Some("1"));
        assert!(span.fields.contains_key("entries"));
    }
    assert_eq!(said(&captured, "the sitemap is stored"), 2);
    assert_eq!(said(&captured, "longer than one may have"), 2);
    assert!(!format!("{captured:?}").contains("secret"));

    let captured = recorded(&store().failing_sitemap(), &FakeFilters::default(), now);
    assert_eq!(reasons(&captured), ["none", "retry"]);
    // It is said once.
    assert_eq!(said(&captured, "tried again"), 1);
    assert!(!format!("{captured:?}").contains("secret"));
}

const WITHOUT: &str = "the sitemap is made without what this extension decides";

#[test]
fn what_extensions_decided_is_told_without_an_address() {
    let now: jiff::Timestamp = "2026-07-01T00:00:00Z".parse().unwrap();
    let page = published("", "x\n");
    let files = [
        ("site.toml", SITE),
        ("content/pages/secret-page.md", page.as_str()),
    ];
    let store = History::of(&[&files]).index(SITE).0;
    let filter = FakeFilter::default()
        .leaving_out(&["/secret-page/"])
        .adding(&["/secret-shop/", "/secret-a/", "/secret-b/"], false);
    let filters = FakeFilters::default()
        .with("acme/decides", filter)
        .with(
            "acme/fails",
            FakeFilter::default().leaving_out(&["*"]).failing_after(0),
        )
        .refusing("/secret-a/", NotAdded::Nothing)
        .refusing("/secret-b/", NotAdded::Nothing);
    let captured = recorded(&store, &filters, now);
    assert_eq!(reasons(&captured), ["none"]);
    let of = |text: &str| {
        let mut events = captured.events.iter();
        let found = events.find(|event| event.message.contains(text));
        found.unwrap().fields.clone()
    };
    let decided = of("an extension decided about the sitemap");
    assert_eq!((&*decided["left_out"], &*decided["added"]), ("1", "1"));
    assert_eq!(of("that an extension adds are not in")["addresses"], "2");
    assert_eq!(of(WITHOUT)["extension"], "acme/fails");
    assert_eq!(said(&captured, WITHOUT), 1);
    assert!(!format!("{captured:?}").contains("secret"));

    // The next server says that again, once, and writes nothing.
    let again = recorded(&store, &FakeFilters::default(), now);
    assert_eq!(reasons(&again), [""; 0]);
    assert_eq!(said(&again, WITHOUT), 1);
}
