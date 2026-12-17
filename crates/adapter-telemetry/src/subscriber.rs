//! Building the diagnostics subscriber and the telemetry lifecycle (data-model.md
//! *Telemetry lifecycle*).

use std::time::Duration;

use tracing::{Dispatch, Level};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;

use crate::endpoint::{ExportSettings, Signal};
use crate::export::{Export, Started, exportable};
use crate::metrics::OtelMetrics;
use crate::settings::{LogFilter, LogFormat};

/// Who is reporting telemetry: sent with exported telemetry so collectors can tell instances
/// apart (FR-016).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceIdentity {
    name: &'static str,
    version: &'static str,
}

impl ServiceIdentity {
    /// The service `name` at `version`.
    #[must_use]
    pub const fn new(name: &'static str, version: &'static str) -> Self {
        Self { name, version }
    }

    /// The service name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The service version.
    #[must_use]
    pub const fn version(&self) -> &'static str {
        self.version
    }
}

/// Everything `Telemetry::init` needs.
#[derive(Clone, Debug)]
pub struct TelemetrySettings {
    filter: LogFilter,
    format: LogFormat,
    color: bool,
    export: Option<ExportSettings>,
    service: ServiceIdentity,
}

impl TelemetrySettings {
    /// Settings that write diagnostics matching `filter` in `format`, coloured when `color` is
    /// true, with no export.
    #[must_use]
    pub const fn new(
        filter: LogFilter,
        format: LogFormat,
        color: bool,
        service: ServiceIdentity,
    ) -> Self {
        Self {
            filter,
            format,
            color,
            export: None,
            service,
        }
    }

    /// The same settings exporting as `export` says, or not exporting when it is `None`.
    #[must_use]
    pub fn with_export(self, export: Option<ExportSettings>) -> Self {
        Self { export, ..self }
    }

    /// The same settings with colour on or off.
    #[must_use]
    pub fn with_color(self, color: bool) -> Self {
        Self { color, ..self }
    }
}

/// Why telemetry could not be set up.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// The exporter for `signal` could not be built, usually because the rest of the collector
    /// address is not a valid URL.
    #[error("could not set up {signal} export to `{url}`")]
    Exporter {
        /// The signal whose exporter failed.
        signal: Signal,
        /// The URL it would have sent to.
        url: String,
        /// What the exporter reported.
        #[source]
        source: opentelemetry_otlp::ExporterBuildError,
    },
}

/// How `Telemetry::shutdown` ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShutdownOutcome {
    /// Nothing was left to send, or everything was sent before the deadline.
    Flushed,
    /// Sending failed before the deadline; the message says why.
    Failed(String),
    /// The deadline passed first; whatever was not sent is abandoned.
    TimedOut,
}

/// The diagnostics subscriber, ready for the binary to install.
pub struct Telemetry {
    dispatch: Dispatch,
    metrics: OtelMetrics,
    export: Option<Export>,
}

impl Telemetry {
    /// Builds the subscriber for `settings`, writing diagnostics to `writer`. Installs nothing
    /// globally: the caller decides how to use [`Telemetry::dispatch`].
    ///
    /// # Errors
    ///
    /// [`TelemetryError`] when export is configured and cannot be set up.
    pub fn init<W>(settings: TelemetrySettings, writer: W) -> Result<Self, TelemetryError>
    where
        W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
    {
        let TelemetrySettings {
            filter,
            format,
            color,
            export,
            service,
        } = settings;
        let started = export
            .as_ref()
            .map(|export| Export::start(export, &service))
            .transpose()?;
        let (export, metrics, tracer) = started.map_or((None, OtelMetrics::default(), None), |s| {
            let Started {
                export,
                metrics,
                tracer,
            } = s;
            (Some(export), metrics, tracer)
        });
        let spans = tracer.map(|tracer| {
            tracing_opentelemetry::layer()
                .with_tracer(tracer)
                .with_filter(filter_fn(|meta| {
                    *meta.level() <= Level::INFO && exportable(meta.target())
                }))
        });
        let filter = filter.env_filter();
        let (human, json) = match format {
            LogFormat::Human => (
                Some(
                    tracing_subscriber::fmt::layer()
                        .with_writer(writer)
                        .with_ansi(color)
                        .compact()
                        .with_filter(filter),
                ),
                None,
            ),
            LogFormat::Json => (
                None,
                Some(
                    tracing_subscriber::fmt::layer()
                        .with_writer(writer)
                        .json()
                        .with_current_span(false)
                        .with_span_list(true)
                        .with_filter(filter),
                ),
            ),
        };
        let subscriber = tracing_subscriber::registry()
            .with(human)
            .with(json)
            .with(spans);
        Ok(Self {
            dispatch: Dispatch::new(subscriber),
            metrics,
            export,
        })
    }

    /// The subscriber, to install once with `tracing::dispatcher::set_global_default` or for a
    /// scope with `tracing::dispatcher::with_default`.
    #[must_use]
    pub const fn dispatch(&self) -> &Dispatch {
        &self.dispatch
    }

    /// The `Metrics` port implementation to pass to use cases. Without export it drops every
    /// value.
    #[must_use]
    pub const fn metrics(&self) -> &OtelMetrics {
        &self.metrics
    }

    /// Flushes and stops export, waiting at most `deadline`; writes one warning to the
    /// diagnostics when export failed or ran out of time. Diagnostics keep working through any
    /// installed copy of the dispatch.
    #[must_use]
    pub fn shutdown(self, deadline: Duration) -> ShutdownOutcome {
        let outcome = match self.export.map(|export| export.shutdown(deadline)) {
            None | Some(Ok(Ok(()))) => ShutdownOutcome::Flushed,
            Some(Ok(Err(message))) => ShutdownOutcome::Failed(message),
            Some(Err(())) => ShutdownOutcome::TimedOut,
        };
        tracing::dispatcher::with_default(&self.dispatch, || match &outcome {
            ShutdownOutcome::Flushed => {}
            ShutdownOutcome::Failed(message) => {
                tracing::warn!(%message, "telemetry export failed; some telemetry was not delivered");
            }
            ShutdownOutcome::TimedOut => {
                tracing::warn!(
                    ?deadline,
                    "telemetry export did not finish in time; the rest was dropped"
                );
            }
        });
        outcome
    }
}
