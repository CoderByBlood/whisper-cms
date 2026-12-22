//! Contract tests for `application::telemetry`: metric descriptors, the `Metrics` port's
//! forwarding, and the catalogue rules (contracts/library-api.md; data-model.md `Counter.name`,
//! `Counter.labels`, `Label.key`, `Label.value`, "Name rules"; FR-008).

use std::cell::RefCell;

use application::telemetry::catalogue::{CATALOGUE, COMMAND_DURATION, catalogue_findings};
use application::telemetry::{Counter, Gauge, Histogram, Label, Metric, MetricKind, Metrics, Unit};
use domain::certificate::CertificateFacts;
use jiff::Timestamp;

const REQUESTS: Counter = Counter::new(
    "whisper.test.requests",
    Unit::Count,
    "Requests handled.",
    &["outcome"],
);
const SIZE: Gauge = Gauge::new("whisper.test.size", Unit::Bytes, "Current size.", &[]);
const LATENCY: Histogram = Histogram::new(
    "whisper.test.latency",
    Unit::Seconds,
    "Time taken.",
    &["route", "outcome"],
);

#[test]
fn descriptors_return_what_they_were_built_with() {
    assert_eq!(REQUESTS.name(), "whisper.test.requests");
    assert_eq!(REQUESTS.unit(), Unit::Count);
    assert_eq!(REQUESTS.description(), "Requests handled.");
    assert_eq!(REQUESTS.labels(), ["outcome"]);
    assert_eq!(SIZE.unit(), Unit::Bytes);
    assert_eq!(LATENCY.labels(), ["route", "outcome"]);
}

#[test]
fn each_descriptor_describes_itself_as_a_metric() {
    let cases = [
        (
            REQUESTS.metric(),
            MetricKind::Counter,
            "whisper.test.requests",
        ),
        (
            LATENCY.metric(),
            MetricKind::Histogram,
            "whisper.test.latency",
        ),
        (SIZE.metric(), MetricKind::Gauge, "whisper.test.size"),
    ];
    for (metric, kind, name) in cases {
        assert_eq!(metric.kind(), kind);
        assert_eq!(metric.name(), name);
    }
    let latency = LATENCY.metric();
    assert_eq!(latency.unit(), Unit::Seconds);
    assert_eq!(latency.description(), "Time taken.");
    assert_eq!(latency.labels(), ["route", "outcome"]);
}

#[test]
fn units_are_written_in_ucum() {
    assert_eq!(Unit::Seconds.ucum(), "s");
    assert_eq!(Unit::Bytes.ucum(), "By");
    assert_eq!(Unit::Count.ucum(), "1");
}

#[test]
fn labels_keep_their_key_and_value() {
    let label = Label::new("outcome", "success");
    assert_eq!(label.key(), "outcome");
    assert_eq!(label.value(), "success");
}

/// Records every call as text, to check that `&M` forwards to `M`.
#[derive(Default)]
struct Calls(RefCell<Vec<String>>);

impl Metrics for Calls {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        self.0
            .borrow_mut()
            .push(format!("add {} {value} {}", counter.name(), labels.len()));
    }

    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]) {
        self.0.borrow_mut().push(format!(
            "record {} {value} {}",
            histogram.name(),
            labels.len()
        ));
    }

    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]) {
        self.0
            .borrow_mut()
            .push(format!("set {} {value} {}", gauge.name(), labels.len()));
    }

    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts) {
        self.0.borrow_mut().push(format!(
            "certificate {} {value} {}",
            gauge.name(),
            certificate.issuer()
        ));
    }
}

fn use_port(metrics: impl Metrics) {
    metrics.add(&REQUESTS, 2, &[Label::new("outcome", "success")]);
    metrics.record(&LATENCY, 0.5, &[]);
    metrics.set(&SIZE, 7.0, &[]);
}

#[test]
fn a_reference_to_a_port_is_a_port() {
    let calls = Calls::default();
    use_port(&calls);
    let name = || "Test".to_owned();
    let facts = CertificateFacts::new(vec![], name(), Timestamp::MIN, Timestamp::MAX).unwrap();
    (&&calls).set_certificate(&SIZE, 1.0, &facts);
    assert_eq!(
        calls.0.borrow().as_slice(),
        [
            "add whisper.test.requests 2 1",
            "record whisper.test.latency 0.5 0",
            "set whisper.test.size 7 0",
            "certificate whisper.test.size 1 Test",
        ]
    );
}

#[test]
fn the_shipped_catalogue_is_valid() {
    assert_eq!(catalogue_findings(CATALOGUE), Vec::<String>::new());
    assert!(
        CATALOGUE
            .iter()
            .any(|m| m.name() == COMMAND_DURATION.name())
    );
    assert_eq!(COMMAND_DURATION.labels(), ["command", "outcome"]);
}

#[test]
fn every_catalogue_metric_is_documented() {
    let docs = include_str!("../../../../docs/contributing/observability.md");
    for metric in CATALOGUE {
        let row = format!(
            "| `{}` | {} | `{}` |",
            metric.name(),
            metric.kind(),
            metric.unit().ucum()
        );
        assert!(
            docs.contains(&row),
            "docs/contributing/observability.md lacks {row}"
        );
    }
}

fn findings_for(metrics: &[Metric]) -> Vec<String> {
    catalogue_findings(metrics)
}

#[test]
fn a_valid_catalogue_has_no_findings() {
    assert_eq!(
        findings_for(&[REQUESTS.metric(), LATENCY.metric(), SIZE.metric()]),
        Vec::<String>::new()
    );
}

#[test]
fn each_name_rule_is_reported_naming_the_metric() {
    let cases: [(Counter, &str); 9] = [
        (
            Counter::new("requests", Unit::Count, "d", &[]),
            "must start with `whisper.`",
        ),
        (Counter::new("whisper.", Unit::Count, "d", &[]), "segment"),
        (
            Counter::new("whisper.Http.count", Unit::Count, "d", &[]),
            "segment",
        ),
        (
            Counter::new("whisper.http..count", Unit::Count, "d", &[]),
            "segment",
        ),
        (
            Counter::new("whisper.9lives", Unit::Count, "d", &[]),
            "segment",
        ),
        (
            Counter::new("whisper.http.wait_seconds", Unit::Count, "d", &[]),
            "unit",
        ),
        (
            Counter::new("whisper.http.requests_total", Unit::Count, "d", &[]),
            "unit",
        ),
        (
            Counter::new("whisper.http.size_bytes", Unit::Count, "d", &[]),
            "unit",
        ),
        (
            Counter::new("whisper.http.requests", Unit::Count, " ", &[]),
            "description",
        ),
    ];
    for (counter, expected) in cases {
        let found = findings_for(&[counter.metric()]);
        assert_eq!(found.len(), 1, "{found:?}");
        let message = found.first().map_or("", String::as_str);
        assert!(message.contains(expected), "{expected} in {message}");
        assert!(
            message.contains(&format!("`{}`", counter.name())),
            "{message}"
        );
    }
}

#[test]
fn duplicate_names_are_reported_once_per_extra_copy() {
    let found = findings_for(&[REQUESTS.metric(), REQUESTS.metric(), LATENCY.metric()]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found
            .iter()
            .all(|m| m.contains("more than once") && m.contains("whisper.test.requests")),
        "{found:?}"
    );
}

#[test]
fn label_keys_follow_the_segment_rule_and_are_unique() {
    let bad_key = Counter::new("whisper.a", Unit::Count, "d", &["Route"]);
    let repeated = Counter::new("whisper.b", Unit::Count, "d", &["route", "route"]);
    let found = findings_for(&[bad_key.metric(), repeated.metric()]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().any(|m| m.contains("label `Route`")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|m| m.contains("label `route` more than once")),
        "{found:?}"
    );
}

#[test]
fn metric_kinds_print_in_lowercase() {
    assert_eq!(MetricKind::Counter.to_string(), "counter");
    assert_eq!(MetricKind::Histogram.to_string(), "histogram");
    assert_eq!(MetricKind::Gauge.to_string(), "gauge");
}
