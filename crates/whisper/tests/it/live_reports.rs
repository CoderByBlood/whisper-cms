//! What an operator can see of a server that keeps in step with its repository (specs/039-live-content-updates US8; FR-030 to
//! FR-032).

use std::fs;
use std::time::{Duration, Instant};

use domain::address::NOTICE_ADDRESS;
use domain::notice::NoticeSender;
use testkit::collector::{ReceivedPoint, TestCollector};

use crate::callers::call;
use crate::live_notice::{SECRET, notify, set_up, store};
use crate::living::{swapped, taken_up};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// Words of the site and of who sends forged notices, which are nowhere else.
const WORDS: &str = "Tarpaulin";
const SENDER: &str = "Sender-Seven";

/// The last value of the metric `name` with `label`, if there is one.
fn value(collector: &TestCollector, name: &str, label: Option<(&str, &str)>) -> Option<f64> {
    let received = collector.received();
    let of = received.metrics.iter().filter(|metric| metric.name == name);
    let fits = |point: &&ReceivedPoint| {
        label.is_none_or(|(key, value)| point.attributes.get(key).is_some_and(|is| is == value))
    };
    let mut points = of.flat_map(|metric| &metric.points).filter(fits);
    let last = points.next_back()?;
    Some(
        last.count
            .map_or(last.value, |_| last.value.max(f64::MIN_POSITIVE)),
    )
}

/// Waits until that is as `expected`.
fn becomes(
    collector: &TestCollector,
    (name, label): (&str, Option<(&str, &str)>),
    expected: impl Fn(f64) -> bool,
) {
    let began = Instant::now();
    loop {
        let is = value(collector, name, label);
        if is.is_some_and(&expected) {
            return;
        }
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "{name} {label:?}: {is:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// One server through all of it: a push, a commit that waits, and a remote that is away.
#[test]
fn everything_is_seen_in_the_metrics_and_nothing_that_nobody_may_know() {
    let site = Site::new(ONE);
    set_up(&site, &site.origin.display().to_string(), "github", "");
    assert_status(&store(&site, SECRET), 0);
    let collector = TestCollector::start().unwrap();
    let endpoint = collector.endpoint();
    let args = ["--log", "info", "--minute", "100"];
    let server = Serving::exporting(&site, &endpoint, &args);
    let healthy = || assert_eq!(server.get("/_whisper/health").status, 200);
    let one = |value: f64| value >= 1.0;
    let none = |value: f64| value == 0.0;
    becomes(&collector, ("whisper.git.remote.ahead", None), none);
    becomes(&collector, ("whisper.live.waiting.since", None), none);

    let notice = || {
        assert_eq!(
            notify(&server, NoticeSender::Github, SECRET, b"{}").status,
            202
        );
    };
    let post = format!(
        "---\ntitle: {WORDS}\nauthor: ana\nstatus: published\ndate: 2026-01-01T00:00:00Z\n---\n{WORDS}\n"
    );
    let commit = site.commit("main", &[("content/posts/one.md", post.as_bytes())]);
    notice();
    let line = taken_up(&server, &commit);
    for field in ["INFO", "items=1", "milliseconds=", "fingerprint=sha256:"] {
        assert!(line.contains(field), "{line}");
    }
    let taken = Some(("outcome", "taken_up"));
    becomes(&collector, ("whisper.live.updates", taken), one);
    becomes(
        &collector,
        ("whisper.live.update.duration", taken),
        |took| took > 0.0,
    );
    let fetched = Some(("outcome", "fetched"));
    becomes(&collector, ("whisper.git.fetches", fetched), one);
    becomes(
        &collector,
        ("whisper.git.fetch.duration", fetched),
        |took| took > 0.0,
    );
    becomes(
        &collector,
        ("whisper.git.notices", Some(("outcome", "taken"))),
        one,
    );

    // Another configuration is served from a new instance, unless that cannot be made: then it waits for as long as it is
    // there.
    let swaps = |outcome| ("whisper.instance.swaps", Some(("outcome", outcome)));
    let took = (
        "whisper.instance.swap.duration",
        Some(("outcome", "swapped")),
    );
    becomes(&collector, ("whisper.instance.present", None), one);
    let waiting = |reason| ("whisper.live.waiting", Some(("reason", reason)));
    let before = site_toml(ONE);
    let configured = before.replace("title = ", "title = \"Another\" # ");
    assert_ne!(configured, before);
    let commit = site.commit("main", &[("site.toml", configured.as_bytes())]);
    notice();
    let line = swapped(&server, &commit);
    for field in ["INFO", "former=", "milliseconds=", "fingerprint=sha256:"] {
        assert!(line.contains(field), "{line}");
    }
    becomes(&collector, swaps("swapped"), one);
    becomes(&collector, took, |took| took > 0.0);
    becomes(&collector, waiting("swap"), none);
    site.commit("main", &[("site.toml", b"nothing")]);
    notice();
    becomes(&collector, swaps("configuration"), one);
    becomes(&collector, waiting("swap"), one);
    becomes(&collector, waiting("invalid"), none);
    becomes(&collector, ("whisper.live.waiting.since", None), |since| {
        since > 1.7e9
    });
    healthy();
    let back = site.commit("main", &[("site.toml", configured.as_bytes())]);
    notice();
    taken_up(&server, &back);
    becomes(&collector, waiting("swap"), none);
    becomes(&collector, ("whisper.live.waiting.since", None), none);

    // The remote is away.
    let elsewhere = site.work.join("elsewhere");
    fs::rename(&site.origin, &elsewhere).unwrap();
    notice();
    becomes(
        &collector,
        ("whisper.git.fetches", Some(("outcome", "unreachable"))),
        one,
    );
    healthy();
    assert_eq!(server.get("/2026/01/01/one/").status, 200);

    hides_what_nobody_may_know(&server, &collector);
}

/// The log of `server` and what it sent to `collector` have the spans, and none of the words of the site.
fn hides_what_nobody_may_know(server: &Serving, collector: &TestCollector) {
    let received = collector.received();
    for name in [
        "whisper.live.look",
        "whisper.live.update",
        "whisper.instance.swap",
        "whisper.git.fetch",
    ] {
        assert!(
            received.spans.iter().any(|span| span.name == name),
            "{name}"
        );
    }
    let log = server.log();
    let sent = format!("{received:?}");
    for word in [WORDS, SECRET, "127.0.0.1"] {
        assert!(!log.contains(word), "{word}: {log}");
        assert!(!sent.contains(word), "{word}");
    }
}

#[test]
fn a_thousand_forged_notices_are_one_line_that_does_not_say_who_sent_them() {
    let site = Site::new(ONE);
    set_up(&site, &site.origin.display().to_string(), "github", "");
    assert_status(&store(&site, SECRET), 0);
    let collector = TestCollector::start().unwrap();
    let server = Serving::exporting(&site, &collector.endpoint(), &["--log", "info"]);

    let forged = format!("sha256={}", "0".repeat(64));
    let headers = [
        ("X-Hub-Signature-256", forged.as_str()),
        ("User-Agent", SENDER),
    ];
    for _ in 0..1_000 {
        let reply = call(server.address, "POST", NOTICE_ADDRESS, &headers, b"{}");
        assert!([401, 429].contains(&reply.status), "{}", reply.status);
    }

    let refused = ("whisper.git.notices", Some(("outcome", "wrong")));
    becomes(&collector, refused, |count| count >= 1.0);
    let log = server.log();
    let lines = log.matches("a notice of new commits was refused").count();
    assert_eq!(lines, 1, "{log}");
    let sent = format!("{:?}", collector.received());
    for word in [SENDER, SECRET, "127.0.0.1"] {
        assert!(!log.contains(word), "{word}: {log}");
        assert!(!sent.contains(word), "{word}");
    }
}
