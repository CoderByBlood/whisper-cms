//! Contract tests of the pages of a site, from its theme and built in
//! (specs/025-theme-runtime contracts/http.md, FR-015 to FR-017, research R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use adapter_http::{IngressRules, Limits};
use application::serving::Answer;
use application::themes::SitePage;
use domain::feed::FeedFormat;
use domain::ingress::{CorsRule, CorsRules, Origin};
use domain::media::MediaType;
use domain::proposal::ErrorStatus;
use domain::theme::{PageHeader, PageKind};
use testkit::fakes::{FakeAnswers, page, site_page};
use testkit::http::Reply;

use crate::support::{Encrypted, HOST, Running, limits, rules};

const POLICY: &str = "base-uri 'none'; object-src 'none'; frame-ancestors 'self'";
/// The SHA-256 of `hello`.
const HELLO: &str = "\"2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824\"";

/// A page of `status` that is `hello`, with `headers`.
fn hello(status: u16, headers: &[(&str, &str)]) -> SitePage {
    let headers = headers
        .iter()
        .map(|(name, value)| PageHeader::new(name, value).unwrap())
        .collect();
    SitePage {
        status,
        headers,
        ..site_page("hello")
    }
}

fn answers() -> FakeAnswers {
    let headers = [
        ("Cache-Control", "max-age=60"),
        ("Content-Security-Policy", "default-src 'self'"),
        ("Link", "</a.css>; rel=preload"),
        ("Link", "</b.css>; rel=preload"),
        ("Vary", "Accept"),
    ];
    FakeAnswers::default()
        .with("/", page("hello"))
        .with("/full/", Answer::Page(hello(200, &headers)))
        .with("/gone/", Answer::Page(hello(410, &[])))
        .with("/built-in/", Answer::BuiltIn(hello(200, &[])))
        .with("/nothing/", Answer::BuiltIn(hello(404, &[])))
        .with(
            "/failed/",
            Answer::ThemeFailed {
                reason: "a secret reason".to_owned(),
            },
        )
        .with(
            "/resting/",
            Answer::ThemeUnavailable {
                retry: Duration::from_millis(41_200),
            },
        )
}

/// Every value of the header `name`, in order.
fn all<'a>(reply: &'a Reply, name: &str) -> Vec<&'a str> {
    let named = reply.headers.iter().filter(|(one, _)| one == name);
    named.map(|(_, value)| value.as_str()).collect()
}

/// The names of the headers of `reply`, those of every answer apart.
fn names(reply: &Reply) -> Vec<&str> {
    let mut names: Vec<_> = reply
        .headers
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !["date", "connection", "strict-transport-security"].contains(name))
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn a_page_has_the_default_headers_and_a_version() {
    let site = Running::new(answers());
    let reply = site.get("/");
    assert_eq!((reply.status, reply.body.as_slice()), (200, &b"hello"[..]));
    for (name, value) in [
        ("cache-control", "no-cache"),
        ("content-length", "5"),
        ("content-security-policy", POLICY),
        ("content-type", "text/html; charset=utf-8"),
        ("etag", HELLO),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(all(&reply, name), [value], "{name}");
    }
    assert_eq!(names(&reply).len(), 6);
    let gone = site.get("/gone/");
    assert_eq!((gone.status, gone.header("etag")), (410, Some(HELLO)));
}

#[test]
fn a_theme_s_policy_stands_beside_the_default_one() {
    let reply = Running::new(answers()).get("/full/");
    let policies = all(&reply, "content-security-policy");
    assert_eq!(policies, [POLICY, "default-src 'self'"]);
    assert_eq!(all(&reply, "cache-control"), ["max-age=60"]);
    let links = ["</a.css>; rel=preload", "</b.css>; rel=preload"];
    assert_eq!(all(&reply, "link"), links);
    assert_eq!(all(&reply, "vary"), ["Accept"]);
}

#[test]
fn a_page_that_varies_does_so_for_other_websites_too() {
    let base = rules().base_address;
    let path = CorsRule::parse_path("/full/", &base).unwrap();
    let app = Origin::parse("https://app.example.com").unwrap();
    let rules = IngressRules {
        cors: CorsRules::new(vec![CorsRule::named(path, vec![app]).unwrap()]).unwrap(),
        ..rules()
    };
    let reply = Running::by(rules, limits(), answers()).get("/full/");
    assert_eq!(all(&reply, "vary"), ["Accept", "Origin"]);
}

#[test]
fn who_has_the_page_is_told_so() {
    let site = Running::new(answers());
    let known = format!("If-None-Match: \"other\", W/{HELLO}");
    let reply = site.ask("GET", "/full/", &[&known]);
    assert_eq!((reply.status, reply.body.len()), (304, 0));
    assert_eq!(
        names(&reply),
        [
            "cache-control",
            "content-security-policy",
            "content-security-policy",
            "etag",
            "vary",
            "x-content-type-options",
        ]
    );
    assert_eq!(all(&reply, "cache-control"), ["max-age=60"]);
    let changed = site.ask("GET", "/full/", &["If-None-Match: \"other\""]);
    assert_eq!(changed.status, 200);
    // Only a page that was found is said to be the same.
    assert_eq!(site.ask("GET", "/gone/", &[&known]).status, 410);
}

#[test]
fn a_built_in_page_is_never_kept() {
    let site = Running::new(answers());
    for (path, status) in [("/built-in/", 200), ("/nothing/", 404)] {
        let reply = site.ask("GET", path, &["If-None-Match: *"]);
        assert_eq!((reply.status, reply.text().as_str()), (status, "hello"));
        assert_eq!(all(&reply, "cache-control"), ["no-store"]);
        assert_eq!(all(&reply, "content-security-policy"), [POLICY]);
        assert_eq!(reply.header("etag"), None);
    }
}

#[test]
fn a_theme_that_gives_nothing_is_a_short_page_without_the_reason() {
    let site = Running::new(answers());
    let failed = site.get("/failed/");
    assert_eq!(failed.status, 500);
    assert_eq!(failed.header("cache-control"), Some("no-store"));
    let text = failed.text();
    assert!(
        text.contains("Reference: ") && !text.contains("secret"),
        "{text}"
    );
    let resting = site.get("/resting/");
    assert_eq!(resting.status, 503);
    assert_eq!(resting.header("cache-control"), Some("no-store"));
    // Rounded up, so that who comes back then is not too early.
    assert_eq!(resting.header("retry-after"), Some("42"));
}

/// Every answer at the address of the search is kept out of search engines, whatever the theme says of
/// it (specs/030-site-search FR-017).
#[test]
fn the_search_page_is_never_indexed() {
    let own = [("X-Robots-Tag", "noarchive")];
    let retry = Duration::from_millis(1_200);
    let answers = answers()
        .searching("/search/", Answer::Page(hello(200, &own)))
        .searching("/built/", Answer::BuiltIn(hello(200, &[])))
        .searching("/beyond/", Answer::BuiltIn(hello(404, &[])))
        .searching("/busy/", Answer::SearchBusy { retry })
        .searching("/broken/", Answer::Malformed);
    let site = Running::new(answers);
    for (path, status, tags) in [
        ("/search/", 200, &["noarchive", "noindex"][..]),
        ("/built/", 200, &["noindex"]),
        ("/beyond/", 404, &["noindex"]),
        ("/busy/", 503, &["noindex"]),
        ("/broken/", 400, &["noindex"]),
        ("/", 200, &[]),
        ("/nothing/", 404, &[]),
    ] {
        let reply = site.get(path);
        assert_eq!(
            (reply.status, all(&reply, "x-robots-tag")),
            (status, tags.to_vec()),
            "{path}"
        );
        let head = site.ask("HEAD", path, &[]);
        assert_eq!(names(&head), names(&reply), "{path}");
    }
    let busy = site.get("/busy/");
    assert_eq!(busy.header("retry-after"), Some("2"));
    assert_eq!(busy.header("cache-control"), Some("no-store"));
    assert!(busy.text().contains("search"), "{}", busy.text());
}

/// The feed of `format` that is `hello`, of the theme or built in.
fn feed(format: FeedFormat, of_theme: bool) -> Answer {
    let page = hello(200, &[]);
    Answer::Page(SitePage {
        route: page.route.clone().filter(|_| of_theme),
        kind: Some(PageKind::Feed(format)),
        ..page
    })
}

/// Feeds, built in or of the theme, say what they are, and are sent again only when they changed
/// (specs/031-feeds contracts/http.md).
#[test]
fn a_feed_is_sent_as_its_format_and_once_while_it_stays_the_same() {
    let retry = Duration::from_millis(1_200);
    let gone = ErrorStatus::new(410).unwrap();
    let answers = answers()
        .with("/feed/", feed(FeedFormat::Rss, false))
        .with("/feed/atom/", feed(FeedFormat::Atom, false))
        .with("/theme/feed/", feed(FeedFormat::Rss, true))
        .with("/busy/feed/", Answer::FeedBusy { retry })
        .with("/gone/feed/", Answer::NoFeed { status: gone });
    let site = Running::new(answers);
    for (path, media) in [
        ("/feed/", "application/rss+xml; charset=utf-8"),
        ("/feed/atom/", "application/atom+xml; charset=utf-8"),
        ("/theme/feed/", "application/rss+xml; charset=utf-8"),
    ] {
        let reply = site.get(path);
        assert_eq!(
            (reply.status, reply.text()),
            (200, "hello".into()),
            "{path}"
        );
        assert_eq!(all(&reply, "content-type"), [media], "{path}");
        assert_eq!(all(&reply, "cache-control"), ["no-cache"], "{path}");
        assert_eq!(reply.header("etag"), Some(HELLO), "{path}");
        let head = site.ask("HEAD", path, &[]);
        assert_eq!((head.status, head.body.len()), (200, 0), "{path}");
        assert_eq!(names(&head), names(&reply), "{path}");
        let known = format!("If-None-Match: {HELLO}");
        let again = site.ask("GET", path, &[&known]);
        assert_eq!((again.status, again.body.len()), (304, 0), "{path}");
        assert_eq!(again.header("etag"), Some(HELLO), "{path}");
        let other = site.ask("GET", path, &["If-None-Match: \"other\""]);
        assert_eq!(
            (other.status, other.text()),
            (200, "hello".into()),
            "{path}"
        );
    }
    let busy = site.get("/busy/feed/");
    assert_eq!(busy.status, 503);
    assert_eq!(busy.header("retry-after"), Some("2"));
    assert_eq!(busy.header("cache-control"), Some("no-store"));
    assert!(busy.text().contains("feeds"), "{}", busy.text());
    // A plugin's status, with a page of the server's own.
    let gone = site.get("/gone/feed/");
    assert_eq!(gone.status, 410);
    assert_eq!(
        gone.header("content-type"),
        Some("text/html; charset=utf-8")
    );
}

#[test]
fn head_has_the_headers_of_the_page_and_other_methods_reach_no_theme() {
    let site = Running::new(answers());
    let (got, head) = (site.get("/full/"), site.ask("HEAD", "/full/", &[]));
    assert_eq!((head.status, head.body.len()), (200, 0));
    assert_eq!(names(&head), names(&got));
    assert_eq!(head.header("content-length"), Some("5"));
    let asked = site.asked();
    assert_eq!(site.ask("POST", "/full/", &[]).status, 405);
    assert_eq!(site.asked(), asked);
}

#[test]
fn a_page_is_the_same_over_http2() {
    let site = Encrypted::new(answers());
    let browser = site.http2();
    let address = format!("https://{HOST}/full/");
    let reply = browser.ask("GET", &address, &[]).unwrap();
    assert_eq!((reply.status, reply.text().as_str()), (200, "hello"));
    let policies = all(&reply, "content-security-policy");
    assert_eq!(policies, [POLICY, "default-src 'self'"]);
    let known = [("if-none-match", HELLO)];
    let known = browser.ask("GET", &address, &known).unwrap();
    assert_eq!((known.status, known.body.len()), (304, 0));
}

/// More than the system keeps for a visitor who does not read.
const LARGE: usize = 24 * 1024 * 1024;

#[test]
fn pages_wait_while_others_that_nobody_reads_take_the_memory() {
    let answers = answers()
        .with("/large/", page(&"x".repeat(LARGE)))
        .with("/feed/", feed(FeedFormat::Rss, false))
        .with_file("/a.jpg", b"0123456789", MediaType::UNKNOWN);
    let limits = Limits {
        page_bytes: 1024 * 1024,
        ..limits()
    };
    let site = Running::within(limits, answers);
    // Larger than all the room, it is sent alone.
    let mut slow = site.asking("/large/");
    let head = slow.head().unwrap();
    let waiting = ["/", "/feed/"].map(|path| site.asking(path));
    let (told, answered) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for mut waiting in waiting {
            let told = told.clone();
            scope.spawn(move || told.send(waiting.answer().unwrap().status));
        }
        let early = answered.recv_timeout(Duration::from_millis(300));
        assert!(early.is_err(), "it did not wait");
        // What is not a page does not wait, nor do the server's health and a page's head.
        assert_eq!(site.get("/a.jpg").status, 200);
        assert_eq!(site.get("/_whisper/health").status, 200);
        assert_eq!(site.ask("HEAD", "/", &[]).status, 200);
        // Once it is read, there is room.
        assert_eq!(slow.body(&head).unwrap().len(), LARGE);
        for _ in 0..2 {
            let late = answered.recv_timeout(Duration::from_secs(20));
            assert_eq!(late, Ok(200));
        }
    });
}

#[test]
fn a_visitor_who_leaves_gives_back_the_room() {
    let limits = Limits {
        page_bytes: 1024 * 1024,
        ..limits()
    };
    let site = Running::within(limits, answers().with("/large/", page(&"x".repeat(LARGE))));
    for _ in 0..3 {
        let mut gone = site.asking("/large/");
        assert_eq!(gone.head().unwrap().status, 200);
    }
    assert_eq!(site.get("/").status, 200);
}
