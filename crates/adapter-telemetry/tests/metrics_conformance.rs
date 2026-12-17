//! `OtelMetrics` against the `Metrics` conformance suite, read back through the SDK's in-memory
//! exporter (contracts/library-api.md; FR-008).

use adapter_telemetry::{OtelMetrics, histogram_boundaries};
use application::telemetry::{Counter, Histogram, Label, Metrics, Unit};
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use testkit::conformance::metrics::{CATALOGUE, Observed, check, series};

/// A provider whose metrics end up in the returned exporter.
fn provider() -> (SdkMeterProvider, InMemoryMetricExporter) {
    let exporter = InMemoryMetricExporter::default();
    let reader = PeriodicReader::builder(exporter.clone()).build();
    (
        SdkMeterProvider::builder().with_reader(reader).build(),
        exporter,
    )
}

/// Flushes `provider` and returns the last batch the exporter received.
fn exported(
    provider: &SdkMeterProvider,
    exporter: &InMemoryMetricExporter,
) -> Vec<ResourceMetrics> {
    let _ = provider.force_flush();
    exporter.get_finished_metrics().unwrap_or_default()
}

/// Attributes as `(key, value)` text pairs.
fn attributes<'a>(kvs: impl Iterator<Item = &'a opentelemetry::KeyValue>) -> Vec<(String, String)> {
    kvs.map(|kv| (kv.key.to_string(), kv.value.to_string()))
        .collect()
}

/// What the exporter received, aggregated as the conformance suite expects.
fn observed(batches: &[ResourceMetrics]) -> Observed {
    let mut observed = Observed::default();
    let metrics = batches
        .iter()
        .flat_map(ResourceMetrics::scope_metrics)
        .flat_map(opentelemetry_sdk::metrics::data::ScopeMetrics::metrics);
    for metric in metrics {
        let labels = |attributes: Vec<(String, String)>| {
            series(
                metric.name(),
                attributes.iter().map(|(k, v)| (k.as_str(), v.as_str())),
            )
        };
        match metric.data() {
            AggregatedMetrics::U64(MetricData::Sum(sum)) => {
                for point in sum.data_points() {
                    #[expect(clippy::cast_precision_loss, reason = "small test values")]
                    let value = point.value() as f64;
                    observed
                        .counters
                        .insert(labels(attributes(point.attributes())), value);
                }
            }
            AggregatedMetrics::F64(MetricData::Histogram(histogram)) => {
                for point in histogram.data_points() {
                    observed.histograms.insert(
                        labels(attributes(point.attributes())),
                        (point.count(), point.sum()),
                    );
                }
            }
            AggregatedMetrics::F64(MetricData::Gauge(gauge)) => {
                for point in gauge.data_points() {
                    observed
                        .gauges
                        .insert(labels(attributes(point.attributes())), point.value());
                }
            }
            _ => {}
        }
    }
    observed
}

#[test]
fn otel_metrics_conform_to_the_port() {
    let (provider, exporter) = provider();
    let metrics = OtelMetrics::new(&provider, CATALOGUE);
    assert_eq!(
        check(&metrics, || observed(&exported(&provider, &exporter))),
        Ok(())
    );
}

#[test]
fn metrics_outside_the_catalogue_are_not_exported() {
    let (provider, exporter) = provider();
    let metrics = OtelMetrics::new(&provider, CATALOGUE);
    let stray = Counter::new("whisper.stray", Unit::Count, "Not declared.", &[]);
    let stray_histogram = Histogram::new("whisper.stray.h", Unit::Seconds, "Not declared.", &[]);
    let stray_gauge =
        application::telemetry::Gauge::new("whisper.stray.g", Unit::Count, "No.", &[]);
    metrics.add(&stray, 1, &[]);
    metrics.record(&stray_histogram, 1.0, &[]);
    metrics.set(&stray_gauge, 1.0, &[Label::new("a", "b")]);
    assert_eq!(
        observed(&exported(&provider, &exporter)),
        Observed::default()
    );
}

#[test]
fn units_descriptions_and_boundaries_are_exported() {
    let (provider, exporter) = provider();
    let metrics = OtelMetrics::new(&provider, CATALOGUE);
    metrics.record(&testkit::conformance::metrics::LATENCY, 0.2, &[]);
    let batches = exported(&provider, &exporter);
    let latency = batches
        .iter()
        .flat_map(ResourceMetrics::scope_metrics)
        .flat_map(opentelemetry_sdk::metrics::data::ScopeMetrics::metrics)
        .find(|m| m.name() == "whisper.conformance.latency");
    assert_eq!(
        latency.map(opentelemetry_sdk::metrics::data::Metric::unit),
        Some("s")
    );
    assert_eq!(
        latency.map(opentelemetry_sdk::metrics::data::Metric::description),
        Some("Values the conformance suite records.")
    );
    let bounds: Vec<f64> = match latency.map(opentelemetry_sdk::metrics::data::Metric::data) {
        Some(AggregatedMetrics::F64(MetricData::Histogram(h))) => h
            .data_points()
            .next()
            .map_or_default(|p| p.bounds().collect()),
        _ => Vec::new(),
    };
    assert_eq!(bounds, histogram_boundaries(Unit::Seconds));
}

#[test]
fn every_unit_has_increasing_boundaries() {
    for unit in [Unit::Seconds, Unit::Bytes, Unit::Count] {
        let bounds = histogram_boundaries(unit);
        assert!(bounds.len() >= 8, "{unit:?}");
        assert!(bounds.windows(2).all(|w| w.first() < w.get(1)), "{unit:?}");
    }
    assert_eq!(histogram_boundaries(Unit::Seconds).first(), Some(&0.005));
    assert_eq!(histogram_boundaries(Unit::Bytes).first(), Some(&1024.0));
    assert_eq!(histogram_boundaries(Unit::Count).first(), Some(&1.0));
}
