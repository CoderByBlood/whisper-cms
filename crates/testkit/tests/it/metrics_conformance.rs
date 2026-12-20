//! The `Metrics` conformance suite against `FakeMetrics`, and against implementations that break
//! each rule, which the suite must reject (contracts/library-api.md; FR-008).

use application::telemetry::{Counter, Gauge, Histogram, Label, Metrics};
use domain::certificate::CertificateFacts;
use testkit::conformance::metrics::{Observed, check};
use testkit::fakes::{FakeMetrics, Recorded};

#[test]
fn the_fake_passes() {
    let fake = FakeMetrics::default();
    assert_eq!(check(&fake, || fake.observed()), Ok(()));
}

#[test]
fn the_fake_keeps_every_call_in_order() {
    let fake = FakeMetrics::default();
    fake.add(
        &testkit::conformance::metrics::REQUESTS,
        2,
        &[Label::new("outcome", "ok")],
    );
    fake.set(&testkit::conformance::metrics::QUEUE, 4.0, &[]);
    let recorded = fake.recorded();
    assert_eq!(recorded.len(), 2);
    assert_eq!(
        recorded
            .first()
            .map(|r| (r.name, r.value, r.labels.clone())),
        Some(("whisper.conformance.requests", 2.0, vec![("outcome", "ok")]))
    );
}

/// Breaks one rule on purpose, forwarding everything else to a `FakeMetrics`.
#[derive(Default)]
struct Broken {
    inner: FakeMetrics,
    rule: Rule,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Rule {
    #[default]
    LoseCounterAdditions,
    LoseLabels,
    FirstGaugeWins,
    KeepInvalidValues,
    LoseCertificates,
}

impl Metrics for Broken {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        let value = if self.rule == Rule::LoseCounterAdditions {
            1
        } else {
            value
        };
        let labels = if self.rule == Rule::LoseLabels {
            &[]
        } else {
            labels
        };
        self.inner.add(counter, value, labels);
    }

    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]) {
        if self.rule == Rule::KeepInvalidValues && !(value.is_finite() && value >= 0.0) {
            self.inner.record(histogram, 0.0, labels);
        } else {
            self.inner.record(histogram, value, labels);
        }
    }

    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]) {
        let earlier = self
            .inner
            .observed()
            .gauges
            .keys()
            .any(|(name, _)| name == gauge.name());
        if !(self.rule == Rule::FirstGaugeWins && earlier) {
            self.inner.set(gauge, value, labels);
        }
    }

    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts) {
        if self.rule != Rule::LoseCertificates {
            self.inner.set_certificate(gauge, value, certificate);
        }
    }
}

#[test]
fn an_implementation_breaking_any_rule_fails_with_a_message() {
    for rule in [
        Rule::LoseCounterAdditions,
        Rule::LoseLabels,
        Rule::FirstGaugeWins,
        Rule::KeepInvalidValues,
        Rule::LoseCertificates,
    ] {
        let broken = Broken {
            inner: FakeMetrics::default(),
            rule,
        };
        let result = check(&broken, || broken.inner.observed());
        assert!(result.as_ref().is_err_and(|m| !m.is_empty()), "{result:?}");
    }
}

#[test]
fn recorded_values_show_their_kind() {
    let fake = FakeMetrics::default();
    fake.record(&testkit::conformance::metrics::LATENCY, 1.5, &[]);
    let recorded: Vec<Recorded> = fake.recorded();
    assert_eq!(
        recorded.first().map(|r| r.kind),
        Some(application::telemetry::MetricKind::Histogram)
    );
    let observed: Observed = fake.observed();
    assert_eq!(observed.histograms.values().next(), Some(&(1, 1.5)));
}
