//! Contract tests of a site that search engines are kept out of (specs/038-sitemaps-discovery FR-014,
//! research R11).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use adapter_http::{IngressRules, Limits};
use application::discovery::RobotsFile;
use application::serving::{Answer, TextFile};
use domain::configuration::Fingerprint;
use domain::ingress::{RateLimit, TrustedProxies};
use domain::media::MediaType;
use domain::theme::PageHeader;
use testkit::fakes::{FakeAnswers, page, site_page};
use testkit::http::{Connection, Reply};

use crate::support::{Encrypted, Running, limits, rules};

const TAG: &str = "noindex, nofollow";

/// What an answer tells search engines, a value for each header.
fn told(reply: &Reply) -> Vec<&str> {
    let headers = reply.headers.iter();
    let headers = headers.filter(|(name, _)| name == "x-robots-tag");
    headers.map(|(_, value)| value.as_str()).collect()
}

fn kept_out() -> IngressRules {
    IngressRules {
        kept_out: true,
        ..rules()
    }
}

fn answers() -> FakeAnswers {
    let retry = Duration::from_secs(9);
    let mut own = site_page("own");
    own.headers
        .push(PageHeader::new("x-robots-tag", "noarchive").unwrap());
    let robots = TextFile::Robots(RobotsFile {
        tag: Fingerprint::of(b""),
        text: "User-agent: *\n".to_owned(),
    });
    FakeAnswers::default()
        .with("/", page("home"))
        .with("/own", Answer::Page(own))
        .with("/built-in", Answer::BuiltIn(site_page("page")))
        .with("/robots.txt", Answer::Text(robots))
        .with("/later", Answer::ThemeUnavailable { retry })
        .searching("/search", page("found"))
        .with(
            "/broken",
            Answer::ThemeFailed {
                reason: "it made no page".to_owned(),
            },
        )
        .with(
            "/old",
            Answer::Redirect {
                location: "/new".to_owned(),
                permanent: true,
            },
        )
        .with("/bad", Answer::Malformed)
        .with_file("/file", b"0123456789", MediaType::UNKNOWN)
        .failing("/damaged")
        .panicking("/panic")
}

const REQUESTS: [(&str, &str, &[&str], u16); 20] = [
    ("GET", "/_whisper/health", &[], 200),
    ("GET", "/", &[], 200),
    ("HEAD", "/", &[], 200),
    ("GET", "/", &["If-None-Match: *"], 304),
    ("GET", "/built-in", &[], 200),
    ("GET", "/robots.txt", &[], 200),
    ("GET", "/robots.txt", &["If-None-Match: *"], 304),
    ("GET", "/later", &[], 503),
    ("GET", "/broken", &[], 500),
    ("GET", "/old", &[], 301),
    ("GET", "/file", &[], 200),
    ("GET", "/file", &["If-None-Match: *"], 304),
    ("GET", "/file", &["Range: bytes=1-2"], 206),
    ("GET", "/file", &["Range: bytes=99-"], 416),
    ("GET", "/nothing", &[], 404),
    ("GET", "/bad", &[], 400),
    ("POST", "/", &["Content-Length: 0"], 405),
    ("GET", "/damaged", &[], 500),
    ("GET", "/panic", &[], 500),
    ("GET", "/", &["Host: b"], 400),
];

#[test]
fn every_answer_says_it_whatever_its_status() {
    let site = Running::by(kept_out(), limits(), answers());
    let open = Running::new(answers());
    for (method, target, headers, status) in REQUESTS {
        let reply = site.ask(method, target, headers);
        assert_eq!(reply.status, status, "{method} {target} {headers:?}");
        assert_eq!(told(&reply), [TAG], "{method} {target} {headers:?}");
        let same = open.ask(method, target, headers);
        assert_eq!((same.status, told(&same).len()), (status, 0), "{target}");
    }
    // Beside what a theme says, and what the server says of a search.
    assert_eq!(told(&site.get("/own")), ["noarchive", TAG]);
    assert_eq!(told(&site.get("/search?q=a")), ["noindex", TAG]);
    assert_eq!(told(&open.get("/own")), ["noarchive"]);
    assert_eq!(told(&open.get("/search?q=a")), ["noindex"]);
}

#[test]
fn who_asks_too_often_or_for_too_much_is_told_it_as_well() {
    let once = IngressRules {
        rate_limit: RateLimit::new(1, Some(1)).ok(),
        trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
        ..kept_out()
    };
    let site = Running::by(once, limits(), answers());
    assert_eq!(site.get("/").status, 200);
    let reply = site.get("/");
    assert_eq!((reply.status, told(&reply)), (429, vec![TAG]));

    let short = Limits {
        address_bytes: 20,
        body_bytes: 1,
        ..limits()
    };
    let site = Running::by(kept_out(), short, answers());
    let reply = site.get("/an-address-that-is-too-long");
    assert_eq!((reply.status, told(&reply)), (414, vec![TAG]));
    let reply = site.ask("GET", "/", &["Content-Length: 9"]);
    assert_eq!((reply.status, told(&reply)), (413, vec![TAG]));
}

#[test]
fn both_ports_and_both_protocols_say_it() {
    let site = Encrypted::by(kept_out(), limits(), answers());
    let reply = site
        .http2()
        .ask("GET", "https://example.com/", &[])
        .unwrap();
    assert_eq!((reply.status, told(&reply)), (200, vec![TAG]));
    let raw = |host: &str| format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
    for (host, status) in [("www.example.com", 301), ("evil.example", 421)] {
        let reply = site.raw(&raw(host));
        assert_eq!((reply.status, told(&reply)), (status, vec![TAG]), "{host}");
    }
    let mut plain = Connection::open(site.plain).unwrap();
    plain.send(&raw("example.com")).unwrap();
    let reply = plain.answer().unwrap();
    assert_eq!((reply.status, told(&reply)), (301, vec![TAG]));
}
