//! Process tests for OTLP export from `whisper` (contracts/whisper-cli.md; FR-014, SC-007,
//! SC-008).

use crate::process;

use std::time::{Duration, Instant};

use process::{run, text};
use testkit::collector::{Received, TestCollector};

fn collector() -> Result<TestCollector, String> {
    TestCollector::start().map_err(|e| e.to_string())
}

/// The `command` label of every `whisper.command.duration` point received.
fn commands(received: &Received) -> Vec<String> {
    received
        .metrics
        .iter()
        .filter(|m| m.name == "whisper.command.duration")
        .flat_map(|m| &m.points)
        .filter_map(|p| p.attributes.get("command").cloned())
        .collect()
}

#[test]
fn without_an_endpoint_nothing_is_sent() -> Result<(), String> {
    let collector = collector()?;
    let output = run(&["self-test"], &[])?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(collector.received(), Received::default());
    Ok(())
}

#[test]
fn the_command_duration_is_sent_to_the_endpoint_from_the_option_or_the_variable()
-> Result<(), String> {
    let by_option = collector()?;
    let endpoint = by_option.endpoint();
    let output = run(&["--otlp-endpoint", &endpoint, "self-test"], &[])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(commands(&by_option.received()), ["self-test"]);
    assert_eq!(
        by_option.received().spans,
        [] as [testkit::collector::ReceivedSpan; 0]
    );

    let by_variable = collector()?;
    let endpoint = by_variable.endpoint();
    let output = run(&["self-test"], &[("WHISPER_OTLP_ENDPOINT", &endpoint)])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(commands(&by_variable.received()), ["self-test"]);
    Ok(())
}

#[test]
fn spans_are_sent_with_their_parents_when_asked_for() -> Result<(), String> {
    for (args, env) in [
        (vec!["--otlp-spans", "self-test"], vec![]),
        (vec!["self-test"], vec![("WHISPER_OTLP_SPANS", "true")]),
    ] {
        let collector = collector()?;
        let endpoint = collector.endpoint();
        let mut env = env;
        env.push(("WHISPER_OTLP_ENDPOINT", endpoint.as_str()));
        let output = run(&args, &env)?;
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let received = collector.received();
        let span = |name: &str| received.spans.iter().find(|s| s.name == name).cloned();
        let command = span("whisper.command").ok_or("no whisper.command span")?;
        let test = span("whisper.self_test").ok_or("no whisper.self_test span")?;
        let step = span("whisper.self_test.step").ok_or("no whisper.self_test.step span")?;
        assert_eq!(test.parent_span_id.as_ref(), Some(&command.span_id));
        assert_eq!(step.parent_span_id.as_ref(), Some(&test.span_id));
        assert_eq!(step.trace_id, command.trace_id);
        assert_eq!(commands(&received), ["self-test"]);
    }
    Ok(())
}

#[test]
fn an_unresponsive_collector_delays_the_exit_by_at_most_two_seconds() -> Result<(), String> {
    let started = Instant::now();
    let plain = run(&["self-test", "--fail", "input"], &[])?;
    let without = started.elapsed();

    let collector = TestCollector::start_unresponsive().map_err(|e| e.to_string())?;
    let endpoint = collector.endpoint();
    let started = Instant::now();
    let output = run(
        &["--otlp-endpoint", &endpoint, "self-test", "--fail", "input"],
        &[],
    )?;
    let with = started.elapsed();

    assert_eq!(output.status.code(), plain.status.code());
    let stderr = text(&output.stderr);
    // The times in what it logged show whether it lost them before its work or after.
    assert!(
        with < without + Duration::from_secs(2),
        "{with:?} against {without:?}: {stderr}"
    );
    // The request timeout (1 s) usually ends the export before the flush deadline (1.5 s).
    assert!(
        stderr.contains("telemetry export failed")
            || stderr.contains("telemetry export did not finish in time"),
        "{stderr}"
    );
    Ok(())
}

#[test]
fn https_and_unallowed_remote_endpoints_are_usage_errors() -> Result<(), String> {
    for endpoint in [
        "https://localhost:4318",
        "http://203.0.113.5:4318",
        "ftp://localhost",
    ] {
        let output = run(&["--otlp-endpoint", endpoint, "self-test"], &[])?;
        assert_eq!(output.status.code(), Some(2), "{endpoint}");
        let stderr = text(&output.stderr);
        assert!(stderr.starts_with("error: "), "{stderr}");
        assert!(stderr.contains(endpoint), "{stderr}");
        assert!(stderr.contains("--otlp-endpoint"), "{stderr}");
        assert_eq!(
            stderr.contains("--otlp-allow-insecure-remote"),
            endpoint.contains("203.0.113.5"),
            "{stderr}"
        );
    }
    let output = run(
        &["--otlp-endpoint", "http://localhost:4318/a b", "self-test"],
        &[],
    )?;
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output.stderr).contains("caused by: "),
        "{}",
        text(&output.stderr)
    );
    Ok(())
}

#[test]
fn a_remote_endpoint_is_accepted_when_allowed() -> Result<(), String> {
    for (args, env) in [
        (
            vec!["--otlp-allow-insecure-remote", "self-test"],
            vec![("WHISPER_OTLP_ENDPOINT", "http://203.0.113.5:4318")],
        ),
        (
            vec!["self-test"],
            vec![
                ("WHISPER_OTLP_ENDPOINT", "http://203.0.113.5:4318"),
                ("WHISPER_OTLP_ALLOW_INSECURE_REMOTE", "true"),
            ],
        ),
    ] {
        let output = run(&args, &env)?;
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    }
    Ok(())
}
