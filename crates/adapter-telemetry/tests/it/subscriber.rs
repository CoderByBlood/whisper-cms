//! Contract tests for `Telemetry::init`, its diagnostics, and `shutdown` without export
//! (contracts/library-api.md; FR-005, FR-006, FR-007, FR-013, SC-005, SC-006).

use crate::support;

use std::time::{Duration, Instant};

use adapter_telemetry::{LogFormat, ShutdownOutcome, Telemetry};
use domain::Sensitive;
use serde_json::Value;
use support::{Buffer, settings};

/// Runs `emit` with the telemetry's subscriber and returns the lines written.
fn diagnostics(
    filter: &str,
    format: LogFormat,
    emit: impl FnOnce(),
) -> Result<Vec<String>, String> {
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let telemetry = Telemetry::init(settings(filter, format)?, move || writer.clone())
        .map_err(|e| e.to_string())?;
    tracing::dispatcher::with_default(telemetry.dispatch(), emit);
    Ok(buffer.lines())
}

fn every_level() {
    tracing::trace!("at trace");
    tracing::debug!("at debug");
    tracing::info!("at info");
    tracing::warn!("at warn");
    tracing::error!("at error");
}

fn levels_in(lines: &[String]) -> Vec<&'static str> {
    ["trace", "debug", "info", "warn", "error"]
        .into_iter()
        .filter(|level| lines.iter().any(|l| l.contains(&format!("at {level}"))))
        .collect()
}

/// A writer whose every write fails, like a closed standard error.
#[derive(Clone, Copy, Default)]
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }
}

#[test]
fn the_default_filter_shows_warnings_and_errors_only() -> Result<(), String> {
    let lines = diagnostics("warn", LogFormat::Human, every_level)?;
    assert_eq!(levels_in(&lines), ["warn", "error"]);
    Ok(())
}

/// A visitor decides how often the HTTP/2 library warns, so it must not write unless it is asked to.
#[test]
fn the_http2_library_is_shown_only_by_name() -> Result<(), String> {
    let warn = || tracing::warn!(target: "h2::proto::streams", "at warn");
    for filter in ["warn", "trace", "info,whisper=debug"] {
        let lines = diagnostics(filter, LogFormat::Human, warn)?;
        assert_eq!(lines, Vec::<String>::new(), "{filter}");
    }
    let lines = diagnostics("error,h2=warn", LogFormat::Human, warn)?;
    assert_eq!(levels_in(&lines), ["warn"]);
    Ok(())
}

#[test]
fn a_lower_level_shows_more() -> Result<(), String> {
    let lines = diagnostics("debug", LogFormat::Human, every_level)?;
    assert_eq!(levels_in(&lines), ["debug", "info", "warn", "error"]);
    Ok(())
}

#[test]
fn target_directives_apply_per_target() -> Result<(), String> {
    let lines = diagnostics("error,chatty=debug", LogFormat::Human, || {
        tracing::debug!(target: "chatty", "from chatty");
        tracing::debug!(target: "quiet", "from quiet");
    })?;
    assert!(lines.iter().any(|l| l.contains("from chatty")), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("from quiet")), "{lines:?}");
    Ok(())
}

#[test]
fn off_shows_nothing() -> Result<(), String> {
    assert_eq!(
        diagnostics("off", LogFormat::Human, every_level)?,
        [] as [std::string::String; 0]
    );
    Ok(())
}

#[test]
fn human_lines_hold_level_message_fields_and_spans_without_colour() -> Result<(), String> {
    let lines = diagnostics("info", LogFormat::Human, || {
        let _outer = tracing::info_span!("outer.span", id = 7).entered();
        tracing::warn!(attempt = 3, "it happened");
    })?;
    let line = lines.first().cloned().unwrap_or_default();
    for part in ["WARN", "it happened", "attempt=3", "outer.span", "id=7"] {
        assert!(line.contains(part), "{part} in {line}");
    }
    assert!(!line.contains('\u{1b}'), "{line}");
    Ok(())
}

#[test]
fn colour_is_written_when_asked_for() -> Result<(), String> {
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let mut colour = settings("warn", LogFormat::Human)?;
    colour = colour.with_color(true);
    let telemetry = Telemetry::init(colour, move || writer.clone()).map_err(|e| e.to_string())?;
    tracing::dispatcher::with_default(telemetry.dispatch(), || tracing::warn!("coloured"));
    assert!(buffer.text().contains('\u{1b}'), "{}", buffer.text());
    Ok(())
}

#[test]
fn every_json_line_is_a_complete_record() -> Result<(), String> {
    let lines = diagnostics("trace", LogFormat::Json, || {
        let _outer = tracing::info_span!("outer.span", id = 7).entered();
        let _inner = tracing::info_span!("inner.span").entered();
        every_level();
        tracing::info!(detail = "two\nlines \"quoted\"", "with a multi-line value");
    })?;
    assert_eq!(lines.len(), 6, "{lines:?}");
    for line in &lines {
        let record: Value = serde_json::from_str(line).map_err(|e| format!("{e}: {line}"))?;
        for key in ["timestamp", "level", "target"] {
            assert!(record.get(key).is_some(), "{key} in {line}");
        }
        assert!(record["fields"]["message"].is_string(), "{line}");
        let spans: Vec<&str> = record["spans"]
            .as_array()
            .map_or_default(|s| s.iter().filter_map(|s| s["name"].as_str()).collect());
        assert_eq!(spans, ["outer.span", "inner.span"], "{line}");
    }
    let last: Value =
        serde_json::from_str(lines.last().map_or("", String::as_str)).map_err(|e| e.to_string())?;
    assert_eq!(last["fields"]["detail"], "two\nlines \"quoted\"");
    Ok(())
}

#[test]
fn a_failing_writer_changes_nothing() -> Result<(), String> {
    let telemetry = Telemetry::init(settings("trace", LogFormat::Human)?, || Broken)
        .map_err(|e| e.to_string())?;
    let result = tracing::dispatcher::with_default(telemetry.dispatch(), || {
        every_level();
        42
    });
    assert_eq!(result, 42);
    assert_eq!(
        telemetry.shutdown(Duration::from_millis(100)),
        ShutdownOutcome::Flushed
    );
    Ok(())
}

#[test]
fn shutdown_without_export_is_flushed_at_once() -> Result<(), String> {
    let telemetry = Telemetry::init(settings("warn", LogFormat::Json)?, Buffer::default)
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    assert_eq!(
        telemetry.shutdown(Duration::from_secs(5)),
        ShutdownOutcome::Flushed
    );
    assert!(started.elapsed() < Duration::from_millis(100));
    Ok(())
}

#[test]
fn setting_up_diagnostics_takes_under_ten_milliseconds() -> Result<(), String> {
    let mut times = (0..11)
        .map(|_| {
            let settings = settings("warn", LogFormat::Human)?;
            let started = Instant::now();
            let telemetry =
                Telemetry::init(settings, Buffer::default).map_err(|e| e.to_string())?;
            let elapsed = started.elapsed();
            drop(telemetry);
            Ok(elapsed)
        })
        .collect::<Result<Vec<_>, String>>()?;
    times.sort();
    let median = times.get(5).copied().unwrap_or_default();
    assert!(median < Duration::from_millis(10), "median {median:?}");
    Ok(())
}

#[test]
fn sensitive_fields_are_redacted_in_every_format() -> Result<(), String> {
    for format in [LogFormat::Human, LogFormat::Json] {
        let lines = diagnostics("info", format, || {
            let secret = Sensitive::new("hunter2");
            let _span = tracing::info_span!("login", password = %secret).entered();
            tracing::warn!(token = ?secret, "rejected {}", secret);
        })?;
        let text = lines.join("\n");
        assert!(text.contains("[redacted]"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
    }
    Ok(())
}
