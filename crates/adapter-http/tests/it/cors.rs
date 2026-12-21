//! Contract tests of what answers tell browsers about other websites
//! (specs/019-ingress-controller FR-016 to FR-019, contracts/http.md row 7 and CORS).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_http::IngressRules;
use application::serving::Answer;
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRule, CorsRules, Origin, RateLimit, TrustedProxies};
use domain::media::MediaType;
use testkit::fakes::FakeAnswers;
use testkit::http::Reply;

use crate::support::{Encrypted, HOST, Running, limits, rules};

const APP: &str = "https://app.example.com";
const FROM_APP: &str = "Origin: https://app.example.com";
const FROM_OTHER: &str = "Origin: https://other.example";
const ASKS: &str = "Access-Control-Request-Method: GET";

/// The rules of a site at `base`: everyone at `everyone`, and one other website at `named`.
fn sharing(base: &str, everyone: &str, named: &str) -> IngressRules {
    let base_address = BaseAddress::parse(base).unwrap();
    let path = |text| CorsRule::parse_path(text, &base_address).unwrap();
    let named = CorsRule::named(path(named), vec![Origin::parse(APP).unwrap()]).unwrap();
    IngressRules {
        cors: CorsRules::new(vec![CorsRule::everyone(path(everyone)), named]).unwrap(),
        base_address,
        ..rules()
    }
}

fn answers() -> FakeAnswers {
    FakeAnswers::default()
        .with("/named/post/", Answer::NoTheme { item: None })
        .with("/named/bad/", Answer::Malformed)
        .with_file("/open/a.jpg", b"0123456789", MediaType::UNKNOWN)
        .with_file("/named/a.jpg", b"0123456789", MediaType::UNKNOWN)
}

fn site(rules: IngressRules) -> Running {
    Running::by(rules, limits(), answers())
}

fn ordinary() -> Running {
    site(sharing("https://example.com/", "/open/", "/named/"))
}

/// The headers of `reply` that concern other websites, in order.
fn shared(reply: &Reply) -> Vec<(&str, &str)> {
    let mut shared: Vec<_> = reply
        .headers
        .iter()
        .filter(|(name, _)| name.starts_with("access-control-") || name == "vary")
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    shared.sort_unstable();
    shared
}

const EXPOSED: (&str, &str) = (
    "access-control-expose-headers",
    "Accept-Ranges, Content-Range, ETag, Retry-After",
);
const VARY: (&str, &str) = ("vary", "Origin");
const ORIGIN: &str = "access-control-allow-origin";

#[test]
fn an_address_without_a_rule_says_nothing() {
    for (target, headers) in [
        ("/", &[FROM_APP][..]),
        ("/opening/", &[FROM_APP]),
        ("/", &[]),
    ] {
        assert_eq!(shared(&ordinary().ask("GET", target, headers)), []);
    }
    let none = site(rules());
    assert_eq!(shared(&none.ask("GET", "/named/post/", &[FROM_APP])), []);
    let asked = none.ask("OPTIONS", "/", &[FROM_APP, ASKS]);
    assert_eq!((asked.status, shared(&asked)), (204, vec![]));
}

#[test]
fn a_rule_for_everyone_permits_everyone() {
    let site = ordinary();
    for headers in [&[][..], &[FROM_APP], &["Origin: null"]] {
        let reply = site.ask("GET", "/open/a.jpg", headers);
        assert_eq!(reply.status, 200);
        assert_eq!(shared(&reply), [(ORIGIN, "*"), EXPOSED], "{headers:?}");
    }
}

#[test]
fn a_rule_that_names_a_website_permits_only_it() {
    let site = ordinary();
    let permitted = site.ask("GET", "/named/post/", &[FROM_APP]);
    assert_eq!(shared(&permitted), [(ORIGIN, APP), EXPOSED, VARY]);
    for headers in [&[][..], &[FROM_OTHER], &["Origin: null"]] {
        let reply = site.ask("GET", "/named/post/", headers);
        // The same answer, without permission.
        assert_eq!((reply.status, &reply.body), (503, &permitted.body));
        assert_eq!(shared(&reply), [VARY], "{headers:?}");
    }
}

#[test]
fn every_kind_of_answer_carries_the_permission() {
    let site = ordinary();
    let tag = site.get("/named/a.jpg").header("etag").unwrap().to_owned();
    let known = format!("If-None-Match: {tag}");
    for (method, target, header, status) in [
        ("GET", "/named/a.jpg", "Accept: */*", 200),
        ("HEAD", "/named/a.jpg", "Accept: */*", 200),
        ("GET", "/named/a.jpg", "Range: bytes=1-2", 206),
        ("GET", "/named/a.jpg", "Range: bytes=99-", 416),
        ("GET", "/named/a.jpg", &known, 304),
        ("GET", "/named/nothing/", "Accept: */*", 404),
        ("GET", "/named/bad/", "Accept: */*", 400),
        ("GET", "/named/post/", "Host: second", 400),
        ("GET", "/named/post/", "Content-Length: 2000000", 413),
        ("POST", "/named/post/", "Accept: */*", 405),
        ("OPTIONS", "/named/post/", "Accept: */*", 405),
    ] {
        let reply = site.ask(method, target, &[FROM_APP, header]);
        assert_eq!(reply.status, status, "{method} {target} {header}");
        assert_eq!(
            shared(&reply),
            [(ORIGIN, APP), EXPOSED, VARY],
            "{method} {target} {header}"
        );
    }
}

#[test]
fn a_rule_for_the_whole_site_covers_health_and_addresses_nobody_can_read() {
    let site = site(sharing("https://example.com/", "/", "/named/"));
    for target in ["/", "/_whisper/health", "/%zz/"] {
        let reply = site.ask("GET", target, &[]);
        assert_eq!(shared(&reply), [(ORIGIN, "*"), EXPOSED], "{target}");
    }
}

#[test]
fn the_paths_of_rules_are_below_the_base_address() {
    let site = site(sharing(
        "https://example.com/blog/",
        "/blog/",
        "/blog/named/",
    ));
    for (target, expected) in [
        ("/blog/x/", &[(ORIGIN, "*"), EXPOSED][..]),
        ("/Blog/Named", &[(ORIGIN, APP), EXPOSED, VARY]),
        ("/named/", &[]),
        ("/_whisper/health", &[]),
    ] {
        assert_eq!(
            shared(&site.ask("GET", target, &[FROM_APP])),
            expected,
            "{target}"
        );
    }
}

#[test]
fn a_question_in_advance_is_answered_without_the_site() {
    let site = ordinary();
    let may = [
        (
            "access-control-allow-headers",
            "If-None-Match, If-Range, Range",
        ),
        ("access-control-allow-methods", "GET, HEAD"),
    ];
    let age = ("access-control-max-age", "600");
    for (target, origin, expected) in [
        (
            "/open/",
            FROM_OTHER,
            vec![may[0], may[1], (ORIGIN, "*"), age],
        ),
        (
            "/named/",
            FROM_APP,
            vec![may[0], may[1], (ORIGIN, APP), age, VARY],
        ),
        ("/named/", FROM_OTHER, vec![VARY]),
        ("/", FROM_APP, vec![]),
    ] {
        let reply = site.ask("OPTIONS", target, &[origin, ASKS]);
        assert_eq!(reply.status, 204);
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        assert_eq!(reply.header("content-length"), None);
        assert_eq!(shared(&reply), expected, "{target} {origin}");
    }
    assert_eq!(site.asked(), 0);
}

#[test]
fn a_question_in_advance_uses_the_allowance_and_a_refusal_can_be_read() {
    let site = site(IngressRules {
        rate_limit: Some(RateLimit::new(1, Some(1)).unwrap()),
        trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
        ..sharing("https://example.com/", "/open/", "/named/")
    });
    let asked = site.ask("OPTIONS", "/named/", &[FROM_APP, ASKS]);
    assert_eq!(asked.status, 204);
    let refused = site.ask("GET", "/named/", &[FROM_APP]);
    assert_eq!(refused.status, 429);
    assert_eq!(shared(&refused), [(ORIGIN, APP), EXPOSED, VARY]);
}

#[test]
fn several_origins_are_nobody() {
    let site = ordinary();
    let reply = site.ask("GET", "/named/post/", &[FROM_APP, FROM_APP]);
    assert_eq!((reply.status, shared(&reply)), (400, vec![VARY]));
}

#[test]
fn the_rules_hold_over_https_with_both_protocols() {
    let rules = sharing("https://example.com/", "/open/", "/named/");
    let site = Encrypted::by(rules, limits(), answers());
    let browser = site.http2();
    let asks = "Access-Control-Request-Method: GET";
    let allowed = [(ORIGIN, APP), EXPOSED, VARY];
    for (method, host, target, headers, status) in [
        ("GET", HOST, "/named/post/", &[FROM_APP][..], 503),
        ("GET", HOST, "/named/a.jpg", &[FROM_APP], 200),
        ("GET", HOST, "/named/a.jpg", &[FROM_OTHER], 200),
        ("GET", HOST, "/open/a.jpg", &[FROM_OTHER], 200),
        ("GET", HOST, "/elsewhere/", &[FROM_APP], 404),
        ("OPTIONS", HOST, "/named/", &[FROM_APP, asks], 204),
        ("OPTIONS", HOST, "/named/", &[FROM_OTHER, asks], 204),
        // For another host than the site's.
        ("GET", "other.example", "/named/post/", &[FROM_APP], 421),
        (
            "OPTIONS",
            "other.example",
            "/named/",
            &[FROM_APP, asks],
            421,
        ),
    ] {
        let lines: Vec<String> = [format!("Host: {host}")]
            .into_iter()
            .chain(headers.iter().map(|line| (*line).to_owned()))
            .collect();
        let text = format!(
            "{method} {target} HTTP/1.1\r\n{}\r\n\r\n",
            lines.join("\r\n")
        );
        let mut connection = site.connect(HOST).unwrap();
        connection.send(&text).unwrap();
        let before = connection.head().unwrap();
        let lower: Vec<(String, &str)> = headers
            .iter()
            .filter_map(|line| line.split_once(": "))
            .map(|(name, value)| (name.to_lowercase(), value))
            .collect();
        let pairs: Vec<(&str, &str)> = lower.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let address = format!("https://{host}{target}");
        let now = browser.ask(method, &address, &pairs).unwrap();
        assert_eq!((before.status, now.status), (status, status), "{text}");
        assert_eq!(shared(&before), shared(&now), "{text}");
        // A refusal can be read too.
        if status == 503 || (status == 421 && method == "GET") {
            assert_eq!(shared(&now), allowed, "{text}");
        }
    }
}
