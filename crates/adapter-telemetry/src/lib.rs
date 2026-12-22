//! The telemetry adapter of WhisperCMS: diagnostics on standard error, the OpenTelemetry
//! implementation of the `Metrics` port, and optional OTLP export (docs/contributing/observability.md).
//!
//! This crate is in the adapter circle (Principle I): it depends on `domain` and `application`,
//! and only binaries depend on it. `domain` and `application` never reach the telemetry backends
//! it uses (FR-012). It installs nothing globally; the binary decides that.

mod endpoint;
mod export;
mod metrics;
mod settings;
mod subscriber;

pub use endpoint::{CollectorEndpoint, EndpointError, ExportSettings, Signal};
pub use metrics::{OtelMetrics, histogram_boundaries};
pub use settings::{LogFilter, LogFilterError, LogFormat, LogFormatError, use_color};
pub use subscriber::{
    ServiceIdentity, ShutdownOutcome, Telemetry, TelemetryError, TelemetrySettings,
};
