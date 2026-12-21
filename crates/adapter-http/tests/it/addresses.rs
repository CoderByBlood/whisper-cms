//! Contract tests of the answers that are not files (specs/018-server-runtime contracts/http.md,
//! FR-010 to FR-015).

use std::sync::atomic::Ordering;

use application::serving::Answer;
use jiff::Timestamp;
use testkit::fakes::FakeAnswers;
use testkit::http::{Connection, Reply};

use crate::support::Running;

fn redirect(location: &str, permanent: bool) -> Answer {
    Answer::Redirect {
        location: location.to_owned(),
        permanent,
    }
}

fn site() -> Running {
    Running::new(
        FakeAnswers::default()
            .with("/post/", Answer::NoTheme { item: None })
            .with("/bad", Answer::Malformed)
            .with("//two", Answer::NoTheme { item: None })
            .with("/old", redirect("/new/?a=1", true))
            .with("/now", redirect("https://example.org/caf\u{e9}", false)),
    )
}

/// The headers of `reply` that a visitor's browser acts on, `Date` apart.
fn told(reply: &Reply) -> Vec<(&str, &str)> {
    reply
        .headers
        .iter()
        .filter(|(name, _)| !["date", "content-length", "connection"].contains(&name.as_str()))
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

#[test]
fn each_answer_is_a_short_page_with_its_status() {
    let site = site();
    let rows = [
        (
            "/post/",
            503,
            "no-store",
            "This site has no theme installed yet.",
        ),
        (
            "/nothing",
            404,
            "no-cache",
            "There is nothing at this address.",
        ),
        (
            "/bad",
            400,
            "no-cache",
            "This address is not written correctly.",
        ),
    ];
    for (path, status, cache, text) in rows {
        let reply = site.get(path);
        assert_eq!(reply.status, status, "{path}");
        let page = reply.text();
        assert!(page.contains(text), "{page}");
        for unwanted in ["<script", "<style", "href", "src", "whisper", path] {
            assert!(path == "/bad" || !page.contains(unwanted), "{page}");
        }
        let mut told = told(&reply);
        told.sort_unstable();
        assert_eq!(
            told,
            [
                ("cache-control", cache),
                ("content-security-policy", "default-src 'none'"),
                ("content-type", "text/html; charset=utf-8"),
                ("strict-transport-security", "max-age=31536000"),
                ("x-content-type-options", "nosniff"),
            ]
        );
        let head = site.ask("HEAD", path, &[]);
        assert_eq!(head.status, status);
        assert_eq!(
            head.header("content-length"),
            reply.header("content-length")
        );
        assert!(reply.header("date").is_some());
    }
    assert_eq!(site.get("/nothing").body, site.get("/hidden").body);
}

#[test]
fn a_redirect_says_where_and_for_how_long() {
    let site = site();
    let reply = site.get("/old");
    assert_eq!((reply.status, reply.body.len()), (301, 0));
    assert_eq!(reply.header("location"), Some("/new/?a=1"));
    assert_eq!(reply.header("cache-control"), Some("max-age=3600"));
    let reply = site.get("/now");
    assert_eq!(reply.status, 302);
    assert_eq!(
        reply.header("location"),
        Some("https://example.org/caf\u{e9}")
    );
    assert_eq!(reply.header("cache-control"), Some("no-cache"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
}

#[test]
fn only_reading_is_allowed() {
    let site = site();
    for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH", "ANYTHING"] {
        let reply = site.ask(method, "/post/", &[]);
        assert_eq!(reply.status, 405, "{method}");
        assert_eq!(reply.header("allow"), Some("GET, HEAD"));
    }
    assert_eq!(site.answers.asked(), []);
}

#[test]
fn the_site_is_asked_for_the_path_as_written_and_nothing_else() {
    let site = site();
    let _ = site.ask(
        "GET",
        "/post/?a=%20b&c",
        &[
            "Forwarded: host=evil",
            "X-Forwarded-Host: evil",
            "X-Original-URL: /bad",
        ],
    );
    let _ = site.get("//two");
    let _ = site.get("http://other.example/post/");
    let _ = site.get("/caf%C3%A9/..%2f");
    let asked = site.answers.asked();
    let paths: Vec<_> = asked
        .iter()
        .map(|(path, query, _)| (path.as_str(), query.as_deref()))
        .collect();
    assert_eq!(
        paths,
        [
            ("/post/", Some("a=%20b&c")),
            ("//two", None),
            ("/post/", None),
            ("/caf%C3%A9/..%2f", None),
        ]
    );
    // One reading of the clock for each request.
    assert_eq!(site.readings.load(Ordering::Relaxed), 4);
    let seconds: Vec<_> = asked
        .iter()
        .map(|(.., moment)| moment.as_second())
        .collect();
    assert_eq!(seconds, [0, 1, 2, 3]);
    assert_eq!(asked[0].2, Timestamp::UNIX_EPOCH);
}

#[test]
fn a_connection_is_used_again_also_by_an_older_client() {
    let site = site();
    let mut connection = Connection::open(site.address).unwrap();
    for _ in 0..3 {
        connection
            .send("GET /post/ HTTP/1.1\r\nHost: a\r\n\r\n")
            .unwrap();
        assert_eq!(connection.answer().unwrap().status, 503);
    }
    let mut old = Connection::open(site.address).unwrap();
    old.send("GET /post/ HTTP/1.0\r\n\r\n").unwrap();
    assert_eq!(old.answer().unwrap().status, 503);
    assert_eq!(old.rest().unwrap(), b"");
}
