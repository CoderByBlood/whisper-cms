//! Contract tests for OTLP export against `TestCollector` (contracts/library-api.md; FR-014,
//! FR-015, FR-016, SC-007).

use crate::support;

use std::time::{Duration, Instant};

use adapter_telemetry::{
    CollectorEndpoint, ExportSettings, LogFormat, ShutdownOutcome, Telemetry, TelemetryError,
};
use application::telemetry::catalogue::COMMAND_DURATION;
use application::telemetry::{Label, Metrics};
use domain::Sensitive;
use support::{Buffer, settings};
use testkit::collector::{Received, TestCollector};

/// Telemetry exporting to `url`, with spans when `spans` is set.
fn exporting(url: &str, spans: bool) -> Result<(Telemetry, Buffer), String> {
    let endpoint = CollectorEndpoint::parse(url, false).map_err(|e| e.to_string())?;
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let settings =
        settings("warn", LogFormat::Human)?.with_export(Some(ExportSettings::new(endpoint, spans)));
    let telemetry = Telemetry::init(settings, move || writer.clone()).map_err(|e| e.to_string())?;
    Ok((telemetry, buffer))
}

/// Emits two nested spans, one with a sensitive field, and records the command metric.
fn work(telemetry: &Telemetry) {
    tracing::dispatcher::with_default(telemetry.dispatch(), || {
        let secret = Sensitive::new("hunter2");
        let _outer = tracing::info_span!("whisper.test.outer", secret = %secret).entered();
        let _inner = tracing::info_span!("whisper.test.inner").entered();
        let _detail = tracing::debug_span!("whisper.test.detail").entered();
        tracing::warn!("inside");
    });
    telemetry.metrics().record(
        &COMMAND_DURATION,
        0.5,
        &[
            Label::new("command", "test"),
            Label::new("outcome", "success"),
        ],
    );
}

/// Runs `work`, shuts down, and returns what the collector received.
fn exported(spans: bool) -> Result<Received, String> {
    let collector = TestCollector::start().map_err(|e| e.to_string())?;
    let (telemetry, _) = exporting(&collector.endpoint(), spans)?;
    work(&telemetry);
    assert_eq!(
        telemetry.shutdown(Duration::from_secs(5)),
        ShutdownOutcome::Flushed
    );
    Ok(collector.received())
}

#[test]
fn metrics_arrive_with_the_service_identity() -> Result<(), String> {
    let received = exported(false)?;
    let metric = received
        .metrics
        .iter()
        .find(|m| m.name == "whisper.command.duration");
    assert_eq!(metric.map(|m| m.unit.as_str()), Some("s"));
    let point = metric.and_then(|m| m.points.first());
    assert_eq!(point.map(|p| (p.count, p.value)), Some((Some(1), 0.5)));
    assert_eq!(
        point
            .and_then(|p| p.attributes.get("command"))
            .map(String::as_str),
        Some("test")
    );
    let resource = received.resources.first().cloned().unwrap_or_default();
    assert_eq!(
        resource.get("service.name").map(String::as_str),
        Some("whisper-test")
    );
    assert_eq!(
        resource.get("service.version").map(String::as_str),
        Some("0.0.0")
    );
    let instance = resource
        .get("service.instance.id")
        .cloned()
        .unwrap_or_default();
    assert_eq!(instance.len(), 32, "{instance}");
    assert!(
        instance.chars().all(|c| c.is_ascii_hexdigit()),
        "{instance}"
    );
    assert_eq!(received.spans, [] as [testkit::collector::ReceivedSpan; 0]);
    Ok(())
}

#[test]
fn spans_arrive_only_when_enabled_with_their_parents_and_redacted() -> Result<(), String> {
    let received = exported(true)?;
    let outer = received
        .spans
        .iter()
        .find(|s| s.name == "whisper.test.outer");
    let inner = received
        .spans
        .iter()
        .find(|s| s.name == "whisper.test.inner");
    assert_eq!(
        inner.and_then(|s| s.parent_span_id.clone()),
        outer.map(|s| s.span_id.clone())
    );
    assert_eq!(inner.map(|s| &s.trace_id), outer.map(|s| &s.trace_id));
    assert_eq!(
        outer
            .and_then(|s| s.attributes.get("secret"))
            .map(String::as_str),
        Some("[redacted]")
    );
    assert!(
        received
            .spans
            .iter()
            .all(|s| s.name != "whisper.test.detail"),
        "debug spans are not exported: {:?}",
        received.spans
    );
    assert!(
        received
            .metrics
            .iter()
            .any(|m| m.name == "whisper.command.duration")
    );
    Ok(())
}

#[test]
fn each_process_gets_its_own_instance_id() -> Result<(), String> {
    let first = exported(false)?;
    let second = exported(false)?;
    let id = |r: &Received| {
        r.resources
            .first()
            .and_then(|a| a.get("service.instance.id").cloned())
    };
    assert_ne!(id(&first), id(&second));
    Ok(())
}

#[test]
fn an_unresponsive_collector_times_out_at_the_deadline() -> Result<(), String> {
    let collector = TestCollector::start_unresponsive().map_err(|e| e.to_string())?;
    let (telemetry, _) = exporting(&collector.endpoint(), true)?;
    work(&telemetry);
    let started = Instant::now();
    assert_eq!(
        telemetry.shutdown(Duration::from_millis(500)),
        ShutdownOutcome::TimedOut
    );
    assert!(
        started.elapsed() < Duration::from_millis(750),
        "{:?}",
        started.elapsed()
    );
    Ok(())
}

#[test]
fn a_refused_connection_fails_within_the_deadline() -> Result<(), String> {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let (telemetry, buffer) = exporting(&format!("http://127.0.0.1:{port}"), true)?;
    work(&telemetry);
    let started = Instant::now();
    let outcome = telemetry.shutdown(Duration::from_secs(5));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        matches!(outcome, ShutdownOutcome::Failed(ref m) if !m.is_empty()),
        "{outcome:?}"
    );
    let warnings = buffer
        .lines()
        .into_iter()
        .filter(|l| l.contains("telemetry export failed"))
        .count();
    assert_eq!(warnings, 1, "{:?}", buffer.lines());
    Ok(())
}

#[test]
fn an_endpoint_the_exporter_rejects_is_an_error_naming_the_signal() -> Result<(), String> {
    for (spans, signal) in [(false, "metrics"), (true, "traces")] {
        let endpoint = CollectorEndpoint::parse("http://localhost:4318/a b", false)
            .map_err(|e| e.to_string())?;
        let settings = settings("warn", LogFormat::Human)?
            .with_export(Some(ExportSettings::new(endpoint, spans)));
        let error = Telemetry::init(settings, Buffer::default).err();
        assert!(
            matches!(error, Some(TelemetryError::Exporter { .. })),
            "{error:?}"
        );
        let message = error.map_or_default(|e| e.to_string());
        assert!(message.contains(signal), "{message}");
        assert!(message.contains("localhost:4318/a b"), "{message}");
    }
    Ok(())
}
