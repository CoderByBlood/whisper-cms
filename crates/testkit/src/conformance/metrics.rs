//! The conformance suite of the `Metrics` port.
//!
//! An implementation under test must be configured with [`CATALOGUE`], the metrics the suite
//! records, and must report what it aggregated as an [`Observed`].

use std::collections::BTreeMap;

use application::telemetry::{Counter, Gauge, Histogram, Label, Metric, MetricKind, Metrics, Unit};
use domain::certificate::CertificateFacts;
use jiff::Timestamp;

use crate::fakes::Recorded;

/// The counter the suite adds to.
pub const REQUESTS: Counter = Counter::new(
    "whisper.conformance.requests",
    Unit::Count,
    "Requests the conformance suite counts.",
    &["outcome"],
);
/// The histogram the suite records in.
pub const LATENCY: Histogram = Histogram::new(
    "whisper.conformance.latency",
    Unit::Seconds,
    "Values the conformance suite records.",
    &["route"],
);
/// The gauge the suite sets.
pub const QUEUE: Gauge = Gauge::new(
    "whisper.conformance.queue",
    Unit::Count,
    "A value the conformance suite sets.",
    &[],
);
/// The gauge the suite sets for a certificate.
pub const CERTIFICATE: Gauge = Gauge::new(
    "whisper.conformance.certificate",
    Unit::Count,
    "A value the conformance suite sets for a certificate.",
    &["names", "issuer"],
);
/// Every metric the suite uses.
pub const CATALOGUE: &[Metric] = &[
    REQUESTS.metric(),
    LATENCY.metric(),
    QUEUE.metric(),
    CERTIFICATE.metric(),
];

/// A metric name and its labels, sorted by key.
pub type Series = (String, Vec<(String, String)>);

/// What an implementation aggregated: counter sums, histogram counts and sums, and gauge values,
/// per series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Observed {
    /// The sum of each counter series.
    pub counters: BTreeMap<Series, f64>,
    /// The number of values and their sum, per histogram series.
    pub histograms: BTreeMap<Series, (u64, f64)>,
    /// The last value of each gauge series.
    pub gauges: BTreeMap<Series, f64>,
}

impl Observed {
    /// Aggregates `recorded` values, in order.
    #[must_use]
    pub fn from_recorded(recorded: &[Recorded]) -> Self {
        recorded.iter().fold(Self::default(), |mut observed, r| {
            let names = r.certificate.as_ref().map(|c| c.names().join(","));
            let certificate = r.certificate.as_ref().zip(names.as_deref());
            let labels = certificate
                .into_iter()
                .flat_map(|(c, names)| [("names", names), ("issuer", c.issuer())])
                .chain(r.labels.iter().copied());
            let series = series(r.name, labels);
            match r.kind {
                MetricKind::Counter => *observed.counters.entry(series).or_default() += r.value,
                MetricKind::Histogram => {
                    let (count, sum) = observed.histograms.entry(series).or_default();
                    *count += 1;
                    *sum += r.value;
                }
                MetricKind::Gauge => {
                    observed.gauges.insert(series, r.value);
                }
            }
            observed
        })
    }
}

/// The series of `name` with `labels`, sorted by key.
#[must_use]
pub fn series<'a>(name: &str, labels: impl IntoIterator<Item = (&'a str, &'a str)>) -> Series {
    let mut labels: Vec<(String, String)> = labels
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    labels.sort();
    (name.to_owned(), labels)
}

/// Checks that `metrics` sums counter additions per label set, keeps histogram values, keeps the
/// last gauge value, keeps labels, and drops values the port contract says to drop. Records
/// through `metrics`, then reads back once through `observe`.
///
/// # Errors
///
/// A message naming each difference between what was observed and what the contract requires.
pub fn check<M: Metrics>(metrics: &M, observe: impl Fn() -> Observed) -> Result<(), String> {
    let ok = [Label::new("outcome", "ok")];
    let failed = [Label::new("outcome", "failed")];
    metrics.add(&REQUESTS, 2, &ok);
    metrics.add(&REQUESTS, 3, &ok);
    metrics.add(&REQUESTS, 1, &failed);
    let home = [Label::new("route", "home")];
    for value in [0.5, 1.5, -1.0, f64::NAN, f64::INFINITY] {
        metrics.record(&LATENCY, value, &home);
    }
    for value in [3.0, 7.0, f64::NAN] {
        metrics.set(&QUEUE, value, &[]);
    }
    let certificates = Vec::from_iter(certificate());
    for value in [1.0, 0.0, f64::NAN] {
        for facts in &certificates {
            metrics.set_certificate(&CERTIFICATE, value, facts);
        }
    }
    compare(&observe())
}

/// The certificate the suite sets a gauge for.
fn certificate() -> Option<CertificateFacts> {
    let names = vec!["a.test".to_owned(), "b.test".to_owned()];
    CertificateFacts::new(names, "Test".to_owned(), Timestamp::MIN, Timestamp::MAX).ok()
}

/// `Ok` when `observed` is what the suite's recordings must aggregate to.
fn compare(observed: &Observed) -> Result<(), String> {
    let expected = Observed {
        counters: BTreeMap::from([
            (series(REQUESTS.name(), [("outcome", "ok")]), 5.0),
            (series(REQUESTS.name(), [("outcome", "failed")]), 1.0),
        ]),
        histograms: BTreeMap::from([(series(LATENCY.name(), [("route", "home")]), (2, 2.0))]),
        gauges: BTreeMap::from([
            (series(QUEUE.name(), []), 7.0),
            (
                series(
                    CERTIFICATE.name(),
                    [("names", "a.test,b.test"), ("issuer", "Test")],
                ),
                0.0,
            ),
        ]),
    };
    if *observed == expected {
        Ok(())
    } else {
        Err(format!(
            "the Metrics contract does not hold:\n  expected {expected:?}\n  observed {observed:?}"
        ))
    }
}
