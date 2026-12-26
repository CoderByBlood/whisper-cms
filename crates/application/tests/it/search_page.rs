//! What the search page tells who shows it, and what leads there (specs/030-site-search
//! contracts/http.md, contracts/host-interface.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Barrier;
use std::thread;
use std::time::Duration;

use application::places::CostlyPlaces;
use application::serving::{Answer, Answers as _, Place};
use application::themes::{Shown, Suggested, Wanted, answer};
use domain::address::{PageNumber, Paged, Target};

use crate::history::SITE;
use crate::served::{Served, ask};
use crate::themed::{asking, called, found, now, post, site_with};

/// Three posts with the word "boat", a page of two at the address `base`.
fn boats(base: &str) -> Served {
    let first = SITE
        .replace("https://example.com/", base)
        .replace("time_zone", "language = \"en\"\ntime_zone");
    let files = [
        (
            "content/posts/a.md",
            post("Boat", 1, "excerpt = \"One.\"", "x\n"),
        ),
        (
            "content/posts/b.md",
            post("Two", 2, "excerpt = \"Two.\"", "A boat of wood\n"),
        ),
        (
            "content/posts/c.md",
            post("Three", 3, "excerpt = \"Three.\"", "A boat of steel\n"),
        ),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    site_with(&first, "\n[permalinks]\nper_page = 2\n", &files)
}

/// The titles in `found`, in order.
fn titles(found: &str) -> Vec<&str> {
    let parts = found.split("\"title\":\"").skip(1);
    parts.map(|rest| rest.split_once('"').unwrap().0).collect()
}

#[test]
fn a_theme_is_told_what_was_typed_what_was_found_and_where_the_other_pages_are() {
    let served = asking(boats("https://example.com/"), &[]);
    let first = found(&served, "/search/?x=1&q=Boat+%22a+b&q=plane");
    assert_eq!(titles(&first), Vec::<&str>::new());
    assert!(first.contains(r#""search":"Boat \"a b""#), "{first}");
    let first = found(&served, "/search/?q=boat%73");
    assert_eq!(titles(&first), ["Boat", "Three"]);
    assert!(first.contains(r#""kind":"search""#), "{first}");
    assert!(
        first.contains(r#""next":"/search/page/2/?q=boats""#),
        "{first}"
    );
    assert!(
        first.contains(r#""page":1,"pages":2,"search":"boats","total":3"#),
        "{first}"
    );
    assert!(!first.contains("previous"), "{first}");
    let second = found(&served, "/search/page/2/?q=boats");
    assert_eq!(titles(&second), ["Two"]);
    assert!(
        second.contains(r#""previous":"/search/?q=boats""#),
        "{second}"
    );
    assert!(!second.contains("next"), "{second}");
    let request = called(&served).1;
    assert!(request.contains(r#""language":"en""#), "{request}");
    assert!(request.contains(r#""search":"/search/""#), "{request}");
}

#[test]
fn a_search_page_without_a_search_has_nothing_but_its_kind() {
    let served = asking(boats("https://example.com/"), &[]);
    let nothing = r#"{"items":[],"kind":"search","page":1,"pages":0,"total":0}"#;
    for request in ["/search/", "/search/?q=", "/search/?p=1"] {
        assert_eq!(found(&served, request), nothing, "{request}");
    }
    // So has one that nobody has searched for yet.
    let target = Paged {
        target: Target::Search,
        page: PageNumber::FIRST,
    };
    let asked = application::extensions::RequestFacts {
        method: "GET".to_owned(),
        path: "/search/".to_owned(),
        query: None,
        headers: Vec::new(),
    };
    let view = served.view(now());
    let shown = answer(
        &served.themes,
        &view,
        &Wanted::Page(Some(&target)),
        &asked,
        Suggested::default(),
    );
    assert!(matches!(shown, Ok(Shown::Page(_))), "{shown:?}");
    assert_eq!(called(&served).2, nothing);
}

#[test]
fn a_page_beyond_the_last_is_not_there() {
    let served = boats("https://example.com/");
    for request in [
        "/search/page/3/?q=boats",
        "/search/page/2/",
        "/search/page/2/?q=plane",
    ] {
        let answer = ask(&served, request, now()).unwrap();
        let Answer::BuiltIn(page) = answer else {
            panic!("{request}: {answer:?}");
        };
        assert_eq!(
            (page.status, page.html.as_str()),
            (404, "built-in not found")
        );
    }
}

#[test]
fn a_search_as_wordpress_writes_it_leads_to_the_search_page() {
    let served = boats("https://example.com/blog/");
    let to = |request: &str| match ask(&served, request, now()).unwrap() {
        Answer::Redirect {
            location,
            permanent: false,
        } => Some(location),
        Answer::BuiltIn(_) => None,
        other => panic!("{request}: {other:?}"),
    };
    let there = |query: &str| Some(format!("/blog/search/?q={query}"));
    assert_eq!(to("/blog/?s=red+boat&post_type=x"), there("red+boat"));
    assert_eq!(to("/blog/?a=1&s=%C3%A9%26q%3D&s=x"), there("%C3%A9%26q%3D"));
    for left_alone in [
        "/blog/?s=",
        "/blog/?q=boat",
        "/blog/",
        "/blog/2026/01/01/a/?s=boat",
    ] {
        assert_eq!(to(left_alone), None, "{left_alone}");
    }
    // Written in another way, the search page is where it always is, with the query.
    let moved = ask(&served, "/blog/Search?q=boat", now()).unwrap();
    let expected = Answer::Redirect {
        location: "/blog/search/?q=boat".to_owned(),
        permanent: true,
    };
    assert_eq!(moved, expected);
}

#[test]
fn too_many_searches_are_asked_to_come_back() {
    let mut served = boats("https://example.com/");
    served.places = CostlyPlaces::with(1, 0, Duration::ZERO);
    served.index.gates = Some([Barrier::new(2), Barrier::new(2)]);
    let [entered, leave] = served.index.gates.as_ref().unwrap();
    thread::scope(|scope| {
        let first = scope.spawn(|| ask(&served, "/search/?q=boat", now()));
        entered.wait();
        let busy = ask(&served, "/search/?q=boat", now());
        let retry = Duration::from_secs(1);
        assert_eq!(busy, Ok(Answer::SearchBusy { retry }));
        // Everything else is answered.
        assert!(ask(&served, "/", now()).is_ok());
        leave.wait();
        assert!(matches!(first.join().unwrap(), Ok(Answer::BuiltIn(_))));
    });
}

#[test]
fn the_search_page_is_found_without_searching() {
    let served = boats("https://example.com/");
    let finding = served.find("/search/", Some("q=boat"), now()).unwrap();
    assert_eq!(finding.item, None);
    let Place::Shown { target, .. } = finding.place else {
        panic!("a page expected");
    };
    assert_eq!(target.target, Target::Search);
}
