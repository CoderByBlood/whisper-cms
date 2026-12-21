//! Contract tests of the checks before the site is asked (specs/019-ingress-controller
//! contracts/http.md rows 2 and 4 to 8, FR-001 to FR-007).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use adapter_http::Limits;
use application::serving::Answer;
use testkit::fakes::FakeAnswers;
use testkit::http::{Connection, Reply};

use crate::support::{Running, limits, rules};

const HOST: &str = "Host: example.com";
const ORIGIN: &str = "Origin: https://app.example.com";
const ASKS: &str = "Access-Control-Request-Method: GET";

fn site() -> Running {
    Running::new(FakeAnswers::default().with("/", Answer::NoTheme { item: None }))
}

/// The request line `line` with `headers`.
pub fn request(line: &str, headers: &[&str]) -> String {
    let headers: String = headers.iter().flat_map(|line| [line, "\r\n"]).collect();
    format!("{line}\r\n{headers}\r\n")
}

impl Running {
    /// The answer to `text`, sent as it is.
    pub fn raw(&self, text: &str) -> Reply {
        let mut connection = Connection::open(self.address).unwrap();
        connection.send(text).unwrap();
        connection.answer().unwrap()
    }
}

/// An address of `length` bytes.
pub fn address(length: usize) -> String {
    format!("/{}", "a".repeat(length - 1))
}

/// Every kind of invalid request, with its status.
pub fn invalid_requests() -> Vec<(String, u16)> {
    let long = format!("GET {} HTTP/1.1", address(8_193));
    let query = format!("GET /?{} HTTP/1.1", "a".repeat(8_191));
    let get = "GET / HTTP/1.1";
    let cases: &[(&str, &[&str], u16)] = &[
        (get, &[], 400),
        (get, &[HOST, HOST], 400),
        (get, &["Host:"], 400),
        (get, &["Host: a b"], 400),
        (get, &["Host: me@example.com"], 400),
        (get, &["Host: example.com/path"], 400),
        (get, &["Host: example.com:port"], 400),
        (get, &["Host: example.com:99999"], 400),
        (get, &["Host: :80"], 400),
        (get, &["Host: [::1"], 400),
        (get, &["Host: [example]"], 400),
        ("GET / HTTP/1.0", &[HOST, HOST], 400),
        ("GET / HTTP/1.0", &["Host:"], 400),
        (get, &[HOST, ORIGIN, ORIGIN], 400),
        (get, &[HOST, "Range: bytes=0-1", "Range: bytes=2-3"], 400),
        (get, &[HOST, "If-Range: \"a\"", "If-Range: \"a\""], 400),
        (get, &[HOST, ASKS, ASKS], 400),
        (&long, &[HOST], 414),
        (&query, &[HOST], 414),
        (get, &[HOST, "Content-Length: 1048577"], 413),
        ("POST / HTTP/1.1", &[HOST], 405),
        ("DELETE / HTTP/1.1", &[HOST], 405),
        ("TRACE / HTTP/1.1", &[HOST], 405),
        ("CONNECT example.com:443 HTTP/1.1", &[HOST], 405),
        ("OPTIONS * HTTP/1.1", &[HOST], 405),
        ("OPTIONS / HTTP/1.1", &[HOST, ORIGIN], 405),
        ("OPTIONS / HTTP/1.1", &[HOST, ASKS], 405),
        ("get / HTTP/1.1", &[HOST], 405),
        ("GET / HTTP/1.1", &[HOST, "Bad Header: a"], 400),
        ("GET / HTTP/1.1", &[HOST, "Content-Length: a"], 400),
        ("GET / HTTP/1.1", &[HOST, "Transfer-Encoding: gzip"], 400),
        (
            "POST / HTTP/1.1",
            &[HOST, "Content-Length: 5", "Content-Length: 6"],
            400,
        ),
        ("GET  / HTTP/1.1", &[HOST], 400),
        ("GET / HTTP/9.9", &[HOST], 400),
    ];
    cases
        .iter()
        .map(|(line, headers, status)| (request(line, headers), *status))
        .collect()
}

#[test]
fn every_invalid_request_is_refused_and_the_site_is_asked_for_nothing() {
    let site = site();
    for (text, status) in invalid_requests() {
        assert_eq!(site.raw(&text).status, status, "{text:.80}");
    }
    assert_eq!(site.asked(), 0);
}

#[test]
fn a_refusal_is_a_short_page_that_is_not_kept() {
    let site = site();
    let long = format!("GET {} HTTP/1.1", address(8_193));
    for (line, headers, title) in [
        ("GET / HTTP/1.1", &[][..], "Bad request"),
        ("GET / HTTP/1.1", &[HOST, ORIGIN, ORIGIN], "Bad request"),
        (&long, &[HOST], "Address too long"),
        (
            "POST / HTTP/1.1",
            &[HOST, "Content-Length: 2000000"],
            "Request too large",
        ),
        ("PUT / HTTP/1.1", &[HOST], "Method not allowed"),
    ] {
        let reply = site.raw(&request(line, headers));
        assert!(
            reply.text().contains(&format!("<h1>{title}</h1>")),
            "{title}"
        );
        assert_eq!(reply.header("cache-control"), Some("no-store"), "{title}");
        assert_eq!(
            reply.header("content-type"),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(reply.header("server"), None);
    }
}

#[test]
fn what_is_at_a_limit_is_accepted() {
    let site = site();
    for (line, headers) in [
        (format!("GET {} HTTP/1.1", address(8_192)), vec![HOST]),
        (format!("GET /?{} HTTP/1.1", "a".repeat(8_190)), vec![HOST]),
        (
            "GET /a HTTP/1.1".to_owned(),
            vec![HOST, "Content-Length: 1048576"],
        ),
    ] {
        let reply = site.raw(&request(&line, &headers));
        assert!(matches!(reply.status, 404 | 503), "{line:.40}");
    }
    assert_eq!(site.asked(), 3);
    let many = |count: usize| {
        let more = (1..count).map(|n| format!("X-{n}: a"));
        let headers: Vec<String> = more.chain([HOST.to_owned()]).collect();
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        site.raw(&request("GET / HTTP/1.1", &headers)).status
    };
    assert_eq!(many(100), 503);
    assert_eq!(many(101), 431);
}

#[test]
fn the_limits_are_those_the_server_is_given() {
    let small = Limits {
        address_bytes: 10,
        body_bytes: 5,
        ..limits()
    };
    let site = Running::by(rules(), small, FakeAnswers::default());
    assert_eq!(site.get(&address(10)).status, 404);
    assert_eq!(site.get(&address(11)).status, 414);
    assert_eq!(site.ask("GET", "/", &["Content-Length: 5"]).status, 404);
    assert_eq!(site.ask("GET", "/", &["Content-Length: 6"]).status, 413);
}

#[test]
fn every_valid_form_of_a_host_is_accepted() {
    let site = site();
    for host in [
        "example.com",
        "EXAMPLE.com:8080",
        "example.com:",
        "my_host",
        "192.0.2.1:80",
        "[::1]",
        "[2001:db8::1]:8080",
        "another.example",
    ] {
        let reply = site.raw(&request("GET / HTTP/1.1", &[&format!("Host: {host}")]));
        assert_eq!(reply.status, 503, "{host}");
    }
    assert_eq!(site.raw("GET / HTTP/1.0\r\n\r\n").status, 503);
    let full = request("GET http://example.com/ HTTP/1.1", &[HOST]);
    assert_eq!(site.raw(&full).status, 503);
}

#[test]
fn of_several_faults_the_first_in_the_documented_order_decides() {
    let site = site();
    let long = address(8_193);
    let large = "Content-Length: 1048577";
    for (line, headers, status) in [
        (
            format!("POST {long} HTTP/1.1"),
            vec![ORIGIN, ORIGIN, large],
            400,
        ),
        (
            format!("POST {long} HTTP/1.1"),
            vec![HOST, ORIGIN, ORIGIN, large],
            400,
        ),
        (format!("POST {long} HTTP/1.1"), vec![HOST, large], 414),
        ("POST / HTTP/1.1".to_owned(), vec![HOST, large], 413),
        (
            "OPTIONS / HTTP/1.1".to_owned(),
            vec![HOST, ORIGIN, ASKS, large],
            413,
        ),
        (
            "OPTIONS / HTTP/1.1".to_owned(),
            vec![HOST, ORIGIN, ASKS],
            204,
        ),
    ] {
        let mut connection = Connection::open(site.address).unwrap();
        connection.send(&request(&line, &headers)).unwrap();
        let reply = connection.head().unwrap();
        assert_eq!(reply.status, status, "{line:.40} {headers:?}");
    }
    assert_eq!(site.asked(), 0);
}

#[test]
fn bytes_after_a_body_are_never_taken_for_a_request() {
    let second = "GET /second HTTP/1.1\r\nHost: a\r\n\r\n";
    for (headers, body) in [
        (&["Content-Length: 5", "Content-Length: 5"][..], "hello"),
        (
            &["Content-Length: 5", "Transfer-Encoding: chunked"],
            "5\r\nhello\r\n0\r\n\r\n",
        ),
        (
            &["Transfer-Encoding: chunked", "Content-Length: 5"],
            "0\r\n\r\n",
        ),
        (&["Content-Length: 2000000"], "hello"),
    ] {
        for method in ["GET", "POST"] {
            let site = site();
            let headers: Vec<&str> = [HOST].iter().chain(headers).copied().collect();
            let first = request(&format!("{method} / HTTP/1.1"), &headers);
            let mut connection = Connection::open(site.address).unwrap();
            connection.send(&format!("{first}{body}{second}")).unwrap();
            let reply = connection.answer().unwrap();
            assert_eq!(reply.header("connection"), Some("close"), "{headers:?}");
            // Closed with bytes unread, so the system may cut it off instead.
            assert_eq!(connection.rest().unwrap_or_default(), b"", "{headers:?}");
            let asked = site.answers.asked();
            assert!(asked.iter().all(|(path, ..)| path == "/"), "{asked:?}");
        }
    }
}

#[test]
fn requests_as_visitors_send_them_are_answered() {
    let site = site();
    let browser = request(
        "GET / HTTP/1.1",
        &[
            HOST,
            "Connection: keep-alive",
            "sec-ch-ua: \"Chromium\";v=\"140\"",
            "Upgrade-Insecure-Requests: 1",
            "User-Agent: Mozilla/5.0 (X11; Linux x86_64)",
            "Accept: text/html,application/xhtml+xml;q=0.9,*/*;q=0.8",
            "Accept: image/avif",
            "Accept-Encoding: gzip, deflate, br, zstd",
            "Cookie: a=1; b=2",
            "If-None-Match: \"a\"",
            "If-None-Match: \"b\"",
        ],
    );
    let feed_reader = request("GET / HTTP/1.1", &[HOST, "A-IM: feed", "Accept: */*"]);
    let monitor = "GET / HTTP/1.0\r\nUser-Agent: monitor\r\n\r\n";
    for sent in [&*browser, &feed_reader, monitor] {
        assert_eq!(site.raw(sent).status, 503, "{sent}");
    }
}
