//! OTLP/HTTP export of metrics and, optionally, spans (research R4, R5; FR-014–FR-016).

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use application::telemetry::catalogue::CATALOGUE;
use opentelemetry::KeyValue;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{MetricExporter, Protocol, SpanExporter, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::trace::{IdGenerator, RandomIdGenerator, SdkTracer, SdkTracerProvider};

use crate::endpoint::{ExportSettings, Signal};
use crate::metrics::OtelMetrics;
use crate::subscriber::{ServiceIdentity, TelemetryError};

/// How long one export request may take before it is abandoned.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(1);

/// Targets whose spans are never exported: the exporter's own stack, so that exporting cannot
/// feed itself.
const UNEXPORTED_TARGETS: [&str; 5] = ["opentelemetry", "hyper", "reqwest", "h2", "tower"];

/// The running export pipelines.
pub struct Export {
    meters: SdkMeterProvider,
    tracers: Option<SdkTracerProvider>,
}

/// What `Export::start` gives `Telemetry`.
pub struct Started {
    pub export: Export,
    pub metrics: OtelMetrics,
    pub tracer: Option<SdkTracer>,
}

impl Export {
    /// Builds the exporters and providers for `settings`, identifying this process as `service`
    /// with a new random instance id.
    pub fn start(
        settings: &ExportSettings,
        service: &ServiceIdentity,
    ) -> Result<Started, TelemetryError> {
        let resource = Resource::builder_empty()
            .with_attributes([
                KeyValue::new("service.name", service.name()),
                KeyValue::new("service.version", service.version()),
                KeyValue::new(
                    "service.instance.id",
                    RandomIdGenerator::default().new_trace_id().to_string(),
                ),
            ])
            .build();
        let url = |signal| settings.endpoint().signal_url(signal);
        let error = |signal| {
            move |source| TelemetryError::Exporter {
                signal,
                url: settings.endpoint().signal_url(signal),
                source,
            }
        };
        // Both exporters use the same base URL, so the first one built reports a bad address.
        let tracers = settings
            .spans()
            .then(|| {
                SpanExporter::builder()
                    .with_http()
                    .with_protocol(Protocol::HttpBinary)
                    .with_endpoint(url(Signal::Traces))
                    .with_timeout(REQUEST_TIMEOUT)
                    .build()
                    .map_err(error(Signal::Traces))
                    .map(|exporter| {
                        SdkTracerProvider::builder()
                            .with_resource(resource.clone())
                            .with_batch_exporter(exporter)
                            .build()
                    })
            })
            .transpose()?;
        let metric_exporter = MetricExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(url(Signal::Metrics))
            .with_timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(error(Signal::Metrics))?;
        let meters = SdkMeterProvider::builder()
            .with_resource(resource)
            .with_reader(PeriodicReader::builder(metric_exporter).build())
            .build();
        Ok(Started {
            metrics: OtelMetrics::new(&meters, CATALOGUE),
            tracer: tracers.as_ref().map(|provider| provider.tracer("whisper")),
            export: Self { meters, tracers },
        })
    }

    /// Flushes and shuts down both pipelines on another thread, waiting at most `deadline`.
    /// `Ok(Ok(()))` when everything was sent, `Ok(Err(message))` when sending failed, and
    /// `Err(())` when the deadline passed first.
    pub fn shutdown(self, deadline: Duration) -> Result<Result<(), String>, ()> {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let results = [
                ("metrics", self.meters.shutdown()),
                ("traces", self.tracers.map_or(Ok(()), |t| t.shutdown())),
            ];
            let failures: Vec<String> = results
                .into_iter()
                .filter_map(|(signal, result)| result.err().map(|e| format!("{signal}: {e}")))
                .collect();
            let _ = sender.send(if failures.is_empty() {
                Ok(())
            } else {
                Err(failures.join("; "))
            });
        });
        receiver.recv_timeout(deadline).map_err(|_| ())
    }
}

/// Whether a span or event from `target` may be exported.
pub fn exportable(target: &str) -> bool {
    !UNEXPORTED_TARGETS
        .iter()
        .any(|excluded| target.starts_with(excluded))
}
