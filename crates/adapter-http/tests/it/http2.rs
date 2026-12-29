//! Contract tests of HTTP/2 (specs/019-ingress-controller contracts/http.md, HTTP/2; FR-039, FR-040).

use std::time::{Duration, Instant};

use application::serving::Answer;
use domain::address::HEALTH_ADDRESS;
use domain::ingress::{RateLimit, TrustedProxies};
use domain::media::MediaType;
use testkit::fakes::{FakeAnswers, Gate, page};
use testkit::http::{Connection, Reply};
use testkit::http2::{Frames, head, kind, status};

use crate::ingress::{address, request};
use crate::support::{Encrypted, HOST, Rules, Running, limits, rules};

fn answers() -> FakeAnswers {
    let redirect = Answer::Redirect {
        location: "/new".to_owned(),
        permanent: true,
    };
    FakeAnswers::default()
        .with("/", page("hello"))
        .with("/old", redirect)
        .with_file("/file", b"0123456789", MediaType::UNKNOWN)
        .with_file("/empty", b"", MediaType::UNKNOWN)
        .with_file("/large", &vec![7; 300_000], MediaType::UNKNOWN)
        .failing("/failing")
        .panicking("/panicking")
}

#[test]
fn the_client_chooses_the_protocol() {
    let site = Encrypted::new(answers());
    for (offered, chosen) in [
        (&["h2", "http/1.1"][..], Some(&b"h2"[..])),
        (&["http/1.1", "h2"], Some(b"h2")),
        (&["http/1.1"], Some(b"http/1.1")),
        (&["other", "http/1.1"], Some(b"http/1.1")),
        (&[], None),
    ] {
        let client = site.client(offered);
        let connection = Connection::encrypted(site.site.address, HOST, &client).unwrap();
        let session = connection.session().unwrap();
        assert_eq!(session.alpn_protocol(), chosen, "{offered:?}");
    }
    let client = site.client(&["other"]);
    assert!(Connection::encrypted(site.site.address, HOST, &client).is_err());
}

#[test]
fn there_is_no_http2_in_plain_text() {
    let site = Running::new(answers());
    let mut connection = Connection::open(site.address).unwrap();
    connection.send("PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n").unwrap();
    assert_eq!(connection.rest().unwrap_or_default(), b"");
    let upgrade = [
        "Connection: Upgrade, HTTP2-Settings",
        "Upgrade: h2c",
        "HTTP2-Settings: AAMAAABkAAQAoAAAAAIAAAAA",
    ];
    assert_eq!(site.ask("GET", "/file", &upgrade).status, 200);
}

#[test]
fn fifty_files_come_over_one_connection() {
    let site = Encrypted::new(answers());
    let browser = site.http2();
    let asked: Vec<_> = (0..50)
        .map(|n| {
            let path = ["/file", "/large", "/empty"][n % 3];
            let address = format!("https://example.com{path}?{n}");
            browser.send("GET", &address, &[], None).unwrap()
        })
        .collect();
    for (n, reply) in browser.answers(asked).into_iter().enumerate() {
        let reply = reply.unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body.len(), [10, 300_000, 0][n % 3]);
    }
    assert_eq!(site.site.asked(), 50);
}

/// What can be compared of an answer: the time and the name of an error differ each time, and a connection
/// is closed over HTTP/1.1 only.
fn comparable(reply: Reply) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let mut headers: Vec<_> = reply
        .headers
        .into_iter()
        .filter(|(name, _)| !matches!(name.as_str(), "date" | "connection" | "retry-after"))
        .collect();
    headers.sort();
    let text = String::from_utf8_lossy(&reply.body);
    let text = text.split("Reference: ").next().unwrap_or_default();
    (reply.status, headers, text.as_bytes().to_vec())
}

/// A method, a host, an address, headers, and the status of the answer.
type Case<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)], u16);

#[test]
fn both_protocols_give_the_same_answers() {
    let site = Encrypted::new(answers());
    let long = address(8_193);
    let asks = ("access-control-request-method", "GET");
    let origin = ("origin", "https://app.example.com");
    let cases: &[Case] = &[
        ("GET", HOST, "/", &[], 200),
        ("HEAD", HOST, "/", &[], 200),
        ("GET", HOST, "/none", &[], 404),
        ("GET", HOST, "/old", &[], 301),
        ("GET", HOST, "/file", &[], 200),
        ("HEAD", HOST, "/large", &[], 200),
        ("GET", HOST, "/large", &[], 200),
        ("GET", HOST, "/file", &[("range", "bytes=2-3")], 206),
        ("GET", HOST, "/file", &[("range", "bytes=20-")], 416),
        ("GET", HOST, "/failing", &[], 500),
        ("GET", HOST, "/panicking", &[], 500),
        ("GET", HOST, HEALTH_ADDRESS, &[], 200),
        ("GET", "192.0.2.1", HEALTH_ADDRESS, &[], 200),
        ("GET", "other.example", "/", &[], 421),
        ("GET", "www.example.com", "/a?b", &[], 301),
        ("GET", "example.com:8443", "/", &[], 200),
        ("GET", HOST, &long, &[], 414),
        ("GET", HOST, "/", &[origin, origin], 400),
        ("GET", HOST, "/", &[("range", "a"), ("range", "b")], 400),
        ("GET", HOST, "/", &[asks, asks], 400),
        ("OPTIONS", HOST, "/", &[origin, asks], 204),
        ("OPTIONS", HOST, "/", &[origin], 405),
        ("POST", HOST, "/", &[], 405),
        ("DELETE", HOST, "/", &[], 405),
    ];
    let browser = site.http2();
    for (method, host, path, headers, status) in cases {
        let lines: Vec<String> = [("Host", *host)]
            .iter()
            .chain(*headers)
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let text = request(&format!("{method} {path} HTTP/1.1"), &lines);
        let mut connection = site.connect(HOST).unwrap();
        connection.send(&text).unwrap();
        let bodyless = *method == "HEAD" || *status == 204;
        let before = if bodyless {
            connection.head().unwrap()
        } else {
            connection.answer().unwrap()
        };
        let whole = format!("https://{host}{path}");
        let now = browser.ask(method, &whole, headers).unwrap();
        assert_eq!(now.status, *status, "{text:.80}");
        assert_eq!(now.header("connection"), None);
        assert_eq!(comparable(now), comparable(before), "{text:.80}");
    }
}

#[test]
fn a_request_names_one_host_in_either_place() {
    let site = Encrypted::new(answers().with_file("/", b"a", MediaType::UNKNOWN));
    let client = site.client(&["h2"]);
    let authority = |host| (":authority", host);
    let host = |host| ("host", host);
    for (named, expected) in [
        (&[authority("example.com")][..], 200),
        (&[host("example.com")], 200),
        (&[authority("example.com"), host("EXAMPLE.com:443")], 200),
        (
            &[authority("example.com:8443"), host("example.com:8443")],
            200,
        ),
        (&[], 400),
        (&[authority("example.com"), host("www.example.com")], 400),
        (&[authority("example.com"), host("example.com:8443")], 400),
        (&[authority("example.com"), host("a b")], 400),
        (&[host("example.com"), host("example.com")], 400),
        (&[authority("me@example.com")], 400),
    ] {
        let first = [(":method", "GET"), (":scheme", "https"), (":path", "/")];
        let request: Vec<_> = first.iter().chain(named).copied().collect();
        let mut frames = Frames::open(site.site.address, HOST, &client, &[]).unwrap();
        // The end of the head, and of the request.
        frames.send(kind::HEADERS, 0x5, 1, &head(&request)).unwrap();
        let answer = loop {
            let frame = frames.read().unwrap();
            if frame.stream == 1 {
                break frame;
            }
        };
        assert_eq!(answer.kind, kind::HEADERS, "{named:?}");
        assert_eq!(status(&answer.content), Some(expected), "{named:?}");
    }
}

#[test]
fn malformed_requests_are_never_passed_on() {
    let site = Encrypted::new(answers());
    let client = site.client(&["h2"]);
    let good = [
        (":method", "GET"),
        (":scheme", "https"),
        (":path", "/"),
        (":authority", "example.com"),
    ];
    for (more, reason) in [
        (("Upper", "a"), "a name in capitals"),
        (("connection", "close"), "a header of the connection"),
        (("transfer-encoding", "chunked"), "an encoding"),
        ((":path", "/other"), "two paths"),
        ((":other", "a"), "an unknown part"),
        (("a b", "c"), "a name with a space"),
        (("a", "b\r\nc: d"), "a value of two lines"),
    ] {
        let request: Vec<_> = good.iter().copied().chain([more]).collect();
        let mut frames = Frames::open(site.site.address, HOST, &client, &[]).unwrap();
        frames.send(kind::HEADERS, 0x5, 1, &head(&request)).unwrap();
        let end = loop {
            let frame = frames.read().unwrap();
            if frame.stream == 1 || frame.kind == kind::GOAWAY {
                break frame;
            }
        };
        assert!(
            matches!(end.kind, kind::RST_STREAM | kind::GOAWAY),
            "{reason}: {end:?}"
        );
    }
    assert_eq!(site.site.asked(), 0);
}

#[test]
fn a_head_that_is_too_large_is_refused() {
    let site = Encrypted::new(answers());
    let browser = site.http2();
    let filling = "a".repeat(17 * 1024);
    let ask = |headers: &[(&str, &str)]| browser.ask("GET", "https://example.com/", headers);
    assert_eq!(ask(&[("x-long", &filling)]).unwrap().status, 431);
    let names: Vec<String> = (0..101).map(|n| format!("x-{n}")).collect();
    let many: Vec<_> = names.iter().map(|name| (name.as_str(), "a")).collect();
    assert_eq!(ask(&many).unwrap().status, 431);
    assert_eq!(ask(&many[..100]).unwrap().status, 200);
    assert_eq!(site.site.asked(), 1);
}

#[test]
fn a_body_ends_its_request_and_not_the_connection() {
    let site = Encrypted::new(answers());
    let browser = site.http2();
    let file = "https://example.com/file";
    for (method, status) in [("POST", 405), ("GET", 200)] {
        let pending = browser.send(method, file, &[], Some(b"hello")).unwrap();
        assert_eq!(browser.answer(pending).unwrap().status, status);
        assert_eq!(browser.ask("GET", file, &[]).unwrap().status, 200);
    }
    let large = "a".repeat(40_000);
    let stated = [("content-length", "1048577")];
    let pending = browser.send("GET", file, &stated, Some(large.as_bytes()));
    // The body is shorter than stated, which is told once the request was refused.
    let reply = browser.answer(pending.unwrap());
    assert!(reply.map_or(true, |reply| reply.status == 413));
    assert_eq!(browser.ask("GET", file, &[]).unwrap().status, 200);
    assert_eq!(site.site.asked(), 4);
}

#[test]
fn requests_over_one_connection_use_the_allowance_of_their_visitor() {
    let few = Rules {
        trusted_proxies: TrustedProxies::new(Vec::new()).unwrap(),
        rate_limit: RateLimit::new(1, Some(3)).ok(),
        ..rules()
    };
    let site = Encrypted::by(few, limits(), answers());
    let browser = site.http2();
    let ask = || browser.ask("GET", "https://example.com/", &[]).unwrap();
    assert_eq!([ask().status, ask().status, ask().status], [200; 3]);
    let refused = ask();
    assert_eq!(refused.status, 429);
    assert!(refused.header("retry-after").is_some());
    // The same visitor over HTTP/1.1.
    let text = "GET / HTTP/1.1\r\nHost: example.com\r\n\r\n";
    assert_eq!(site.raw(text).status, 429);
}

#[test]
fn requests_in_progress_finish_when_the_server_stops() {
    let gate = Gate::default();
    let site = Encrypted::new(answers().waiting("/slow", &gate));
    let browser = site.http2();
    let slow: Vec<_> = (0..3)
        .map(|_| {
            browser
                .send("GET", "https://example.com/slow", &[], None)
                .unwrap()
        })
        .collect();
    gate.reached(3);
    let idle = site.http2();
    site.site.stopper.stop();
    while Connection::open(site.site.address).is_ok() {}
    gate.open();
    for pending in slow {
        assert_eq!(browser.answer(pending).unwrap().status, 200);
    }
    // What is on its way when the server stops is still answered, so only later requests are refused.
    let began = Instant::now();
    while idle.ask("GET", "https://example.com/", &[]).is_ok() {
        assert!(began.elapsed() < Duration::from_secs(10), "still answered");
    }
    assert_eq!(site.site.stopped().closed, 0);
}
