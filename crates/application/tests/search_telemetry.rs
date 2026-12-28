//! What a search records: how many words and results, its outcome and its time, and never a word of it
//! (specs/030-site-search FR-016, contracts/http.md). In a binary of its own, as it captures the
//! telemetry of its thread.

use std::sync::Barrier;
use std::sync::atomic::Ordering;
use std::thread;

use application::index::Among;
use application::places::Places as _;
use application::search::{SearchError, SearchQuestion, search};
use application::visibility::Visitors;
use domain::address::PageNumber;
use domain::content::ContentKind;
use domain::search::{SearchTerms, Typed};
use testkit::fakes::FakePlaces;
use testkit::telemetry::{Captured, capture};

#[expect(dead_code, reason = "this test uses only part of the sites")]
#[path = "it/support/history.rs"]
mod history;
#[path = "it/support/nth.rs"]
#[expect(dead_code, reason = "this test needs no reading that fails")]
mod nth;
#[expect(dead_code, reason = "this test uses only part of the served site")]
#[path = "it/support/served.rs"]
mod served;
#[path = "it/support/mod.rs"]
mod support;
#[expect(dead_code, reason = "this test uses only part of the themes")]
#[path = "it/support/themed.rs"]
mod themed;

use history::SITE;
use served::{Served, ask};
use std::sync::Arc;
use themed::{now, post, site, site_with};

/// What `served` records of a visitor who asks for `request`.
fn recorded(served: &Served, request: &str) -> Captured {
    let (_, mut captured) = capture(|_| ask(served, request, now()));
    captured.metrics = served.metrics.recorded();
    captured
}

fn boats() -> Served {
    site(&[(
        "content/posts/a.md",
        &post("Hidden-title", 2, "", "A boat\n"),
    )])
}

#[test]
fn a_search_records_numbers_and_its_outcome_and_no_word() {
    let damaged = boats();
    // The first read is of a redirect at the address.
    damaged.index.left.store(1, Ordering::Relaxed);
    for (served, query, words, results, outcome) in [
        (&boats(), "boat+a", "2", Some("1"), "found"),
        (&boats(), "wreckage", "1", Some("0"), "nothing"),
        (&damaged, "boat", "1", None, "failed"),
    ] {
        let captured = recorded(served, &format!("/search/?q={query}"));
        check(&captured, words, results, outcome);
    }
}

/// Checks that `captured` has one search of `words` with `results` and `outcome`, and no word of it.
fn check(captured: &Captured, words: &str, results: Option<&str>, outcome: &str) {
    let spans = captured.spans.iter();
    let spans: Vec<_> = spans.filter(|span| span.name == "whisper.search").collect();
    assert_eq!(spans.len(), 1, "{outcome}: {spans:?}");
    let field = |name: &str| spans.first()?.fields.get(name).map(String::as_str);
    assert_eq!(field("words"), Some(words));
    assert_eq!(field("results"), results);
    assert_eq!(field("outcome"), Some(outcome));
    let metrics = captured.metrics.iter();
    let own: Vec<_> = metrics
        .filter(|metric| metric.name.starts_with("whisper.search."))
        .collect();
    let names: Vec<_> = own.iter().map(|metric| metric.name).collect();
    assert_eq!(
        names,
        ["whisper.search.searches", "whisper.search.duration"]
    );
    assert!(
        own.iter()
            .all(|metric| metric.labels == [("outcome", outcome)])
    );
    let everything = format!("{captured:?}").to_lowercase();
    for word in ["boat", "wreckage", "hidden"] {
        assert!(!everything.contains(word), "{word}: {everything}");
    }
}

#[test]
fn a_search_for_which_there_is_no_place_is_busy() {
    let mut served = boats();
    served.places = Arc::new(FakePlaces::one());
    served.index.gates = Some([Barrier::new(2), Barrier::new(2)]);
    let [entered, leave] = served.index.gates.as_ref().unwrap();
    thread::scope(|scope| {
        let first = scope.spawn(|| ask(&served, "/search/?q=boat", now()));
        entered.wait();
        // Told only of this thread, and counted before the other search ends.
        let captured = recorded(&served, "/search/?q=boat");
        leave.wait();
        assert!(first.join().unwrap().is_ok());
        check(&captured, "1", None, "busy");
    });
}

#[test]
fn asking_for_the_page_without_words_is_no_search() {
    let captured = recorded(&boats(), "/search/?q=+-boat");
    assert!(
        captured
            .spans
            .iter()
            .all(|span| span.name != "whisper.search")
    );
    let mut names = captured.metrics.iter().map(|metric| metric.name);
    assert!(names.all(|name| !name.starts_with("whisper.search.")));
}

#[test]
fn a_site_without_a_search_records_none() {
    let served = site_with(
        SITE,
        "\n[search]\nenabled = false\n",
        &[("content/posts/a.md", &post("A", 2, "", "A boat\n"))],
    );
    let words = SearchTerms::read(&Typed::new("boat"), None);
    let question = SearchQuestion {
        terms: &words,
        kinds: &[ContentKind::Post],
        among: Among::All,
        by_date: false,
        page: PageNumber::FIRST,
        size: 1,
        hurried: false,
    };
    let visitors = Visitors::new(&served.index, now());
    let found = search(&visitors, &question, served.places.turn(), &served.metrics);
    assert_eq!(found, Err(SearchError::Off));
    assert_eq!(served.metrics.recorded(), []);
}
