//! Contract test of what a server records (specs/018-server-runtime FR-024, research R14): in a
//! binary of its own, as it captures the telemetry of every thread.

use std::sync::Arc;
use std::time::Duration;

use adapter_http::{IngressRules, Instance, Limits, Listening, Server};
use application::discovery::RobotsFile;
use application::serving::{Answer, TextFile};
use application::telemetry::MetricKind;
use application::themes::SitePage;
use domain::configuration::{BaseAddress, Fingerprint};
use domain::discovery::SitemapFile;
use domain::feed::FeedFormat;
use domain::ingress::{CorsRules, RateLimit};
use domain::media::MediaType;
use domain::theme::PageKind;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases, Recorded, page, site_page};
use testkit::http::{Connection, ask, get};
use testkit::telemetry::capture_process;
use tracing::Level;

/// Requests, and how each is recorded.
const REQUESTS: [(&str, &str, &[&str], &str); 23] = [
    ("GET", "/_whisper/health", &[], "health"),
    ("GET", "/secret-post?secret=2", &[], "page"),
    ("GET", "/secret-post", &["If-None-Match: *"], "not_modified"),
    ("GET", "/secret-built-in", &[], "built_in"),
    ("GET", "/secret-own", &[], "theme_failed"),
    ("GET", "/secret-later", &[], "theme_unavailable"),
    ("GET", "/secret-busy?q=secret", &[], "search_busy"),
    ("GET", "/secret-feed", &[], "built_in"),
    ("GET", "/secret-feeds-busy", &[], "feed_busy"),
    ("GET", "/secret-map", &[], "sitemap"),
    ("GET", "/secret-robots", &[], "robots"),
    ("GET", "/secret-map-later", &[], "sitemap_writing"),
    ("HEAD", "/secret-old", &[], "redirect"),
    ("GET", "/secret-file", &[], "media"),
    ("GET", "/secret-file", &["If-None-Match: *"], "not_modified"),
    ("GET", "/secret-file", &["Range: bytes=1-2"], "partial"),
    ("GET", "/secret-file", &["Range: bytes=99-"], "bad_range"),
    ("GET", "/secret-nothing", &[], "not_found"),
    ("GET", "/secret-bad", &[], "malformed"),
    ("POST", "/secret-post", &[], "bad_method"),
    ("SECRET", "/secret-post", &[], "bad_method"),
    ("GET", "/secret-damaged", &[], "failed"),
    ("GET", "/secret-panic", &[], "failed"),
];

/// The built-in feed, which is `xml`.
fn feed(xml: &str) -> SitePage {
    SitePage {
        route: None,
        kind: Some(PageKind::Feed(FeedFormat::Rss)),
        ..site_page(xml)
    }
}

/// The rules for crawlers.
fn robots() -> Answer {
    Answer::Text(TextFile::Robots(RobotsFile {
        tag: Fingerprint::of(b"secret"),
        text: "secret".to_owned(),
    }))
}

fn answers() -> FakeAnswers {
    FakeAnswers::default()
        .with("/secret-post", page("secret"))
        .with("/secret-built-in", Answer::BuiltIn(site_page("secret")))
        .with(
            "/secret-own",
            Answer::ThemeFailed {
                reason: "it made no page".to_owned(),
            },
        )
        .with(
            "/secret-later",
            Answer::ThemeUnavailable {
                retry: Duration::from_secs(9),
            },
        )
        .with("/secret-feed", Answer::Page(feed("secret")))
        .with(
            "/secret-feeds-busy",
            Answer::FeedBusy {
                retry: Duration::from_secs(1),
            },
        )
        .with_sitemap("/secret-map", SitemapFile::Whole, Some("secret"))
        .with("/secret-robots", robots())
        .with(
            "/secret-map-later",
            Answer::Unwritten {
                retry: Duration::from_secs(10),
            },
        )
        .searching(
            "/secret-busy",
            Answer::SearchBusy {
                retry: Duration::from_secs(1),
            },
        )
        .with(
            "/secret-old",
            Answer::Redirect {
                location: "/secret-new".to_owned(),
                permanent: true,
            },
        )
        .with("/secret-bad", Answer::Malformed)
        .with_file("/secret-file", b"0123456789", MediaType::UNKNOWN)
        .failing("/secret-damaged")
        .panicking("/secret-panic")
}

/// The rules of a site that sets none.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn rules() -> IngressRules {
    IngressRules {
        rate_limit: Some(RateLimit::default()),
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://example.com/").unwrap(),
        additional_hosts: Vec::new(),
        kept_out: false,
    }
}

/// The label of `method`.
fn label(method: &str) -> &'static str {
    match method {
        "GET" => "get",
        "HEAD" => "head",
        _ => "other",
    }
}

/// Checks that every request was counted and timed.
fn check_metrics(recorded: &[Recorded]) {
    let counted: Vec<_> = recorded
        .iter()
        .filter(|metric| metric.name == "whisper.http.requests")
        .map(|metric| (metric.kind, metric.labels.clone()))
        .collect();
    let mut labels: Vec<_> = REQUESTS
        .iter()
        .map(|(asked, .., outcome)| vec![("method", label(asked)), ("outcome", *outcome)])
        .collect();
    labels.push(vec![("method", "get"), ("outcome", "failed")]);
    labels.push(vec![("method", "other"), ("outcome", "unreadable")]);
    let labels: Vec<_> = labels
        .into_iter()
        .map(|mut labels| {
            labels.push(("protocol", "1.1"));
            (MetricKind::Counter, labels)
        })
        .collect();
    assert_eq!(counted, labels);
    let timed = recorded
        .iter()
        .filter(|metric| metric.name == "whisper.http.request.duration");
    assert!(
        timed
            .clone()
            .all(|metric| (0.0..Duration::from_secs(30).as_secs_f64()).contains(&metric.value))
    );
    assert_eq!(timed.count(), REQUESTS.len() + 1);
}

#[test]
fn each_request_is_recorded_without_what_the_visitor_sent() {
    let captured = capture_process();
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let server = Server::bind(Listening::BehindProxy("127.0.0.1:0".parse().unwrap())).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let running = std::thread::spawn(move || {
        server.run(
            Limits::default(),
            Arc::new(Instance::new(
                Arc::new(answers()),
                Arc::new(FakeRequestPhases::default()),
                rules(),
            )),
            Timestamp::now,
            metrics,
        )
    });
    let secrets = ["Cookie: secret=1", "X-Forwarded-For: 203.0.113.9"];
    let mut statuses = Vec::new();
    for (method, target, headers, _) in REQUESTS {
        let headers: Vec<_> = secrets.iter().chain(headers).copied().collect();
        statuses.push(ask(address, method, target, &headers).unwrap().status);
    }
    let shown = get(address, "/secret-damaged").unwrap().text();
    let mut unreadable = Connection::open(address).unwrap();
    unreadable.send("secret\r\n\r\n").unwrap();
    assert_eq!(unreadable.answer().unwrap().status, 400);
    let _ = unreadable.rest();
    stopper.stop();
    assert_eq!(running.join().unwrap().closed, 0);
    let captured = captured();

    let spans: Vec<_> = captured
        .spans
        .iter()
        .filter(|span| span.name == "whisper.http.request")
        .map(|span| {
            let field = |name: &str| span.fields[name].clone();
            assert_eq!(span.fields.len(), 3);
            (field("method"), field("outcome"), field("status"))
        })
        .collect();
    let expected: Vec<_> = REQUESTS
        .iter()
        .zip(&statuses)
        .map(|((asked, .., outcome), status)| {
            (
                label(asked).to_owned(),
                (*outcome).to_owned(),
                status.to_string(),
            )
        })
        .collect();
    assert_eq!(spans[..expected.len()], expected);

    let events = |message: &str| {
        captured
            .events
            .iter()
            .filter(|event| event.message == message)
            .collect::<Vec<_>>()
    };
    let answered = events("request answered");
    assert_eq!(answered.len(), REQUESTS.len() + 1);
    assert!(
        answered
            .iter()
            .all(|event| event.level == Level::INFO && event.spans == ["whisper.http.request"])
    );
    let failed = events("a request could not be answered");
    assert_eq!(failed.len(), 4);
    assert!(failed.iter().all(|event| event.level == Level::ERROR
        && event.spans == ["whisper.http.request"]
        && !event.fields["reason"].is_empty()));
    assert!(shown.contains(&failed[3].fields["reference"]), "{shown}");
    assert_eq!(events("request refused").len(), 1);

    let recorded = metrics.recorded();
    check_metrics(&recorded);
    let everything = format!("{captured:?}{recorded:?}").to_lowercase();
    for visitor in ["secret", "203.0.113.9", "127.0.0.1"] {
        assert!(!everything.contains(visitor), "{visitor}: {everything}");
    }
}
