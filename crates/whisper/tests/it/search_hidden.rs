//! Process tests that a search tells nothing of what visitors do not see (specs/030-site-search US3).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use testkit::http::Reply;

use crate::searching::{asking, post, settings, titles};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site};

/// What visitors search for here.
const SEARCHES: [&str; 5] = ["merger", "boats", "merger boats", "\"the merger\"", "ana"];

/// A site with two posts, one result on a page, and `files`.
fn site(files: &[(&str, &str)]) -> Site {
    let site = Site::new(ONE);
    let toml = settings("en", "\n[permalinks]\nper_page = 1\n");
    let (one, two) = (
        post(1, "One", "", "Boats"),
        post(2, "Two", "", "More boats, and nets"),
    );
    let open = [
        ("site.toml", &toml),
        ("content/posts/one.md", &one),
        ("content/posts/two.md", &two),
    ];
    let mut all: Vec<(&str, &[u8])> = Vec::new();
    all.extend(open.map(|(path, text)| (path, text.as_bytes())));
    all.extend(files.iter().map(|(path, text)| (*path, text.as_bytes())));
    site.commit("main", &all);
    site
}

/// Everything of `reply` but its moment.
fn shown(reply: Reply) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let headers = reply.headers.into_iter().filter(|(name, _)| name != "date");
    (reply.status, headers.collect(), reply.body)
}

/// The status, the headers, and the body of an answer.
type Told = (u16, Vec<(String, String)>, Vec<u8>);

/// What `site` answers to each search on the first three pages.
fn answers(site: &Site) -> Vec<Told> {
    let server = Serving::start(site, &[]);
    let mut answers = Vec::new();
    for search in SEARCHES {
        let first = asking(search);
        let query = first.split_once('?').unwrap().1;
        for page in ["", "page/2/", "page/3/"] {
            answers.push(shown(server.get(&format!("/search/{page}?{query}"))));
        }
    }
    answers
}

/// Scenarios 1 and 3.
#[test]
fn a_site_with_hidden_items_answers_every_search_as_the_site_without_them() {
    let without = answers(&site(&[]));
    assert_eq!(without.len(), 15);
    let text = post(9, "The merger", "", "The merger of boats");
    let page = |status: &str, more: &str| {
        format!(
            "---\ntitle: The merger\nauthor: ana\nstatus: {status}\n{more}---\nThe merger of boats\n"
        )
    };
    let hidden = [
        ("content/posts/draft.md", text.replace("published", "draft")),
        (
            "content/posts/private.md",
            text.replace("published", "private"),
        ),
        (
            "content/posts/later.md",
            text.replace("published", "scheduled")
                .replace("2025-", "2999-"),
        ),
        ("content/pages/above.md", page("private", "")),
        (
            "content/pages/below.md",
            page("published", "parent: above\n"),
        ),
    ];
    let hidden = hidden.each_ref().map(|(path, text)| (*path, text.as_str()));
    assert_eq!(answers(&site(&hidden)), without);
    // The comparison sees a visible one.
    assert_ne!(answers(&site(&[("content/posts/open.md", &text)])), without);
}

/// Scenario 2: without anything being done, from its moment on.
#[test]
fn a_scheduled_post_is_found_from_its_moment_on() {
    let moment = Timestamp::now() + SignedDuration::from_secs(8);
    let moment = moment.round(jiff::Unit::Second).unwrap();
    let text = post(9, "The merger", "", "Words").replace("published", "scheduled");
    let text = text.replace("2025-12-09T00:00:00Z", &moment.to_string());
    let server = Serving::start(&site(&[("content/posts/later.md", &text)]), &[]);
    let mut before = 0;
    let began = Instant::now();
    loop {
        let asked = Timestamp::now();
        let found = titles(&server, "merger");
        let answered = Timestamp::now();
        if answered < moment {
            assert_eq!(found, [""; 0]);
            before += 1;
        } else if asked >= moment {
            assert_eq!(found, ["The merger"]);
            break;
        }
        assert!(began.elapsed() < Duration::from_mins(1));
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        before > 0,
        "the server started too late to be asked before the moment"
    );
}
