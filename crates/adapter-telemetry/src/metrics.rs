//! The OpenTelemetry implementation of the `Metrics` port (research R3).

use std::collections::BTreeMap;

use application::telemetry::{Counter, Gauge, Histogram, Label, Metric, MetricKind, Metrics, Unit};
use domain::certificate::CertificateFacts;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Meter, MeterProvider};
use opentelemetry_sdk::metrics::SdkMeterProvider;

/// Records metrics through OpenTelemetry instruments, one per catalogue entry, created once at
/// construction. Values for metrics outside the catalogue, and values the port contract says to
/// drop, are dropped.
#[derive(Clone, Debug, Default)]
pub struct OtelMetrics {
    counters: BTreeMap<&'static str, opentelemetry::metrics::Counter<u64>>,
    histograms: BTreeMap<&'static str, opentelemetry::metrics::Histogram<f64>>,
    gauges: BTreeMap<&'static str, opentelemetry::metrics::Gauge<f64>>,
}

impl OtelMetrics {
    /// Creates an instrument for every metric in `catalogue` on `provider`'s meter `whisper`,
    /// with the metric's unit and description, and for histograms the bucket boundaries of
    /// [`histogram_boundaries`].
    #[must_use]
    pub fn new(provider: &SdkMeterProvider, catalogue: &[Metric]) -> Self {
        let meter = provider.meter("whisper");
        catalogue.iter().fold(Self::default(), |metrics, metric| {
            metrics.with(&meter, metric)
        })
    }

    /// This set of instruments plus one for `metric`.
    fn with(mut self, meter: &Meter, metric: &Metric) -> Self {
        let name = metric.name();
        let unit = metric.unit().ucum();
        let description = metric.description();
        match metric.kind() {
            MetricKind::Counter => {
                let counter = meter
                    .u64_counter(name)
                    .with_unit(unit)
                    .with_description(description)
                    .build();
                self.counters.insert(name, counter);
            }
            MetricKind::Histogram => {
                let histogram = meter
                    .f64_histogram(name)
                    .with_unit(unit)
                    .with_description(description)
                    .with_boundaries(histogram_boundaries(metric.unit()).to_vec())
                    .build();
                self.histograms.insert(name, histogram);
            }
            MetricKind::Gauge => {
                let gauge = meter
                    .f64_gauge(name)
                    .with_unit(unit)
                    .with_description(description)
                    .build();
                self.gauges.insert(name, gauge);
            }
        }
        self
    }
}

/// The labels as OpenTelemetry attributes.
fn attributes(labels: &[Label]) -> Vec<KeyValue> {
    labels
        .iter()
        .map(|l| KeyValue::new(l.key(), l.value()))
        .collect()
}

impl Metrics for OtelMetrics {
    fn add(&self, counter: &Counter, value: u64, labels: &[Label]) {
        if let Some(instrument) = self.counters.get(counter.name()) {
            instrument.add(value, &attributes(labels));
        }
    }

    fn record(&self, histogram: &Histogram, value: f64, labels: &[Label]) {
        if let Some(instrument) = self
            .histograms
            .get(histogram.name())
            .filter(|_| value.is_finite() && value >= 0.0)
        {
            instrument.record(value, &attributes(labels));
        }
    }

    fn set(&self, gauge: &Gauge, value: f64, labels: &[Label]) {
        if let Some(instrument) = self.gauges.get(gauge.name()).filter(|_| value.is_finite()) {
            instrument.record(value, &attributes(labels));
        }
    }

    fn set_certificate(&self, gauge: &Gauge, value: f64, certificate: &CertificateFacts) {
        if let Some(instrument) = self.gauges.get(gauge.name()).filter(|_| value.is_finite()) {
            let attributes = [
                KeyValue::new("names", certificate.names().join(",")),
                KeyValue::new("issuer", certificate.issuer().to_owned()),
            ];
            instrument.record(value, &attributes);
        }
    }
}

/// The histogram bucket boundaries used for each unit: from 5 ms to 10 s for seconds, 1 KiB to
/// 16 MiB for bytes, and 1 to 1,000 for counts.
#[must_use]
pub const fn histogram_boundaries(unit: Unit) -> &'static [f64] {
    match unit {
        Unit::Seconds => &[
            0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
        ],
        Unit::Bytes => &[
            1_024.0,
            4_096.0,
            16_384.0,
            65_536.0,
            262_144.0,
            1_048_576.0,
            4_194_304.0,
            16_777_216.0,
        ],
        Unit::Count => &[
            1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1_000.0,
        ],
    }
}
