//! What visitors search for is written nowhere (specs/030-site-search FR-016).

use std::thread;
use std::time::{Duration, Instant};

use testkit::collector::{ReceivedSpan, TestCollector};
use testkit::http::ask;

use crate::searching::{asking, post, settings};
use crate::serving::{Serving, whisper};
use crate::site_repository::{ONE, Site};

/// One visitor behind the proxy of this machine.
const VISITOR: [&str; 1] = ["X-Forwarded-For: 203.0.113.7"];

/// The word that no log may have. It is no name of a file, either.
const MARKED: &str = "zauberwort";

#[test]
fn a_word_that_is_searched_for_is_in_no_log_and_no_telemetry() {
    let collector = TestCollector::start().unwrap();
    let endpoint = collector.endpoint();
    let site = Site::new(ONE);
    let toml = settings(
        "de",
        "\n[rate_limit]\nrequests_per_minute = 60\nburst = 60\n",
    );
    let text = post(1, "Eins", "", "Ein Zauberwort steht hier");
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("content/posts/a.md", text.as_bytes()),
        ],
    );
    let args = [
        "serve",
        "--listen",
        "127.0.0.1:0",
        "--format",
        "json",
        "--otlp-endpoint",
        &endpoint,
        "--otlp-spans",
    ];
    let command = whisper(
        &site,
        &args,
        &[
            ("WHISPER_LOG", "trace"),
            ("RUST_LOG", "trace"),
            ("OTEL_BSP_SCHEDULE_DELAY", "100"),
        ],
    );
    let server = Serving::running(command);
    let good = asking(MARKED);
    assert!(server.get(&good).text().contains("Eins"));
    for bad in [
        format!("/search/page/9/?q={MARKED}"),
        format!("/search/?q=%FF{MARKED}%"),
        format!("/search/?q=%22{MARKED}"),
        format!("/search/?q=-{MARKED}"),
        format!("/search/?q={}", format!("{MARKED}+").repeat(300)),
        format!("/?s={MARKED}"),
        format!("/search?q={MARKED}"),
        format!("/search/{MARKED}/?q=x"),
        format!("/%zz?q={MARKED}"),
    ] {
        assert!(server.get(&bad).status < 500, "{bad}");
    }
    let posted = ask(server.address, "POST", &good, &[]).unwrap();
    assert_eq!(posted.status, 405);
    // More at once than there is room for, and more than one visitor may ask.
    let statuses: Vec<u16> = thread::scope(|scope| {
        let asked: Vec<_> = (0..80)
            .map(|_| scope.spawn(|| ask(server.address, "GET", &good, &VISITOR).unwrap().status))
            .collect();
        asked.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert!(statuses.contains(&429), "{statuses:?}");
    let log = server.log().to_lowercase();
    assert!(log.contains("whisper.http.request"), "{log}");
    assert!(!log.contains(MARKED), "{log}");
    // The numbers of a search are told, and nothing else of it.
    let numbers = [("words", "1"), ("results", "1"), ("outcome", "found")];
    let told = |span: &ReceivedSpan| {
        let mut numbers = numbers.iter();
        span.name == "whisper.search"
            && numbers.all(|(name, value)| span.attributes.get(*name).is_some_and(|is| is == value))
    };
    let began = Instant::now();
    while !collector.received().spans.iter().any(told) {
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{:?}",
            collector.received()
        );
        thread::sleep(Duration::from_millis(50));
    }
    let received = format!("{:?}", collector.received()).to_lowercase();
    assert!(!received.contains(MARKED), "{received}");
}
