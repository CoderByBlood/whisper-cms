//! The in-memory fake of the `Metrics` port.

use std::sync::{Mutex, PoisonError};

use application::telemetry::{Counter, Gauge, Histogram, Label, MetricKind, Metrics};

use domain::certificate::CertificateFacts;

use crate::conformance::metrics::Observed;

/// One value passed to a `Metrics` port.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    /// The metric's name.
    pub name: &'static str,
    /// Counter, histogram, or gauge.
    pub kind: MetricKind,
    /// The value, as given (counter values converted to `f64`).
    pub value: f64,
    /// The labels, in the order given.
    pub labels: Vec<(&'static str, &'static str)>,
    /// The certificate it is for, for a value of `set_certificate`.
    pub certificate: Option<CertificateFacts>,
}

/// Keeps every valid value passed to it, in order. Values the port contract says to drop are
/// dropped.
#[derive(Debug, Default)]
pub struct FakeMetrics {
    // Interior mutability: the port records through `&self`, and tests share one fake between
    // the code under test and their assertions. A `Mutex` keeps the fake `Sync` for code that
    // records from several threads.
    recorded: Mutex<Vec<Recorded>>,
}

impl FakeMetrics {
    /// Every value kept so far, in the order it was passed.
    #[must_use]
    pub fn recorded(&self) -> Vec<Recorded> {
        self.recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The values kept so far, aggregated as an exporter would: counter sums, histogram counts
    /// and sums, and the last gauge value, per metric and label set.
    #[must_use]
    pub fn observed(&self) -> Observed {
        Observed::from_recorded(&self.recorded())
    }

    fn keep(&self, name: &'static str, kind: MetricKind, value: f64, labels: &[Label]) {
        self.push(Recorded {
            name,
            kind,
            value,
            labels: labels.iter().map(|l| (l.key(), l.value())).collect(),
            certificate: None,
        });
    }

    fn push(&self, recorded: Recorded) {
        self.recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(recorded);
    }
}

impl Metrics for FakeMetrics {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "test values are small; exact above 2^53 is not needed"
        )]
        let value = value as f64;
        self.keep(counter.name(), MetricKind::Counter, value, labels);
    }

    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]) {
        if value.is_finite() && value >= 0.0 {
            self.keep(histogram.name(), MetricKind::Histogram, value, labels);
        }
    }

    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]) {
        if value.is_finite() {
            self.keep(gauge.name(), MetricKind::Gauge, value, labels);
        }
    }

    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts) {
        if value.is_finite() {
            self.push(Recorded {
                name: gauge.name(),
                kind: MetricKind::Gauge,
                value,
                labels: Vec::new(),
                certificate: Some(certificate.clone()),
            });
        }
    }
}
