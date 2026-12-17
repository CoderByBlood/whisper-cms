//! Process tests for `whisper`'s diagnostics: levels, filters, formats, and output streams
//! (contracts/whisper-cli.md; FR-003, FR-005, FR-006, FR-013, SC-006).

#[path = "support/process.rs"]
mod process;

use std::io::Read;
use std::process::Stdio;

use process::{command, run, text};
use serde_json::Value;

/// The `self-test` levels that appear on standard error.
fn levels(stderr: &str) -> Vec<&'static str> {
    ["trace", "debug", "info", "warn", "error"]
        .into_iter()
        .filter(|level| stderr.contains(&format!("self-test {level}")))
        .collect()
}

#[test]
fn by_default_only_warnings_and_errors_are_shown() -> Result<(), String> {
    let output = run(&["self-test"], &[])?;
    assert_eq!(levels(&text(&output.stderr)), ["warn", "error"]);
    assert_eq!(text(&output.stdout), "self-test passed\n");
    Ok(())
}

#[test]
fn the_log_option_sets_the_level() -> Result<(), String> {
    for args in [
        ["--log", "debug", "self-test"],
        ["self-test", "--log", "debug"],
    ] {
        let output = run(&args, &[])?;
        assert_eq!(
            levels(&text(&output.stderr)),
            ["debug", "info", "warn", "error"],
            "{args:?}"
        );
    }
    Ok(())
}

#[test]
fn the_variable_sets_the_level_and_the_option_overrides_it() -> Result<(), String> {
    let output = run(&["self-test"], &[("WHISPER_LOG", "trace")])?;
    assert_eq!(
        levels(&text(&output.stderr)),
        ["trace", "debug", "info", "warn", "error"]
    );
    let output = run(
        &["--log", "error", "self-test"],
        &[("WHISPER_LOG", "trace")],
    )?;
    assert_eq!(levels(&text(&output.stderr)), ["error"]);
    Ok(())
}

#[test]
fn json_lines_are_complete_records_with_their_spans() -> Result<(), String> {
    let output = run(
        &["--log-format", "json", "--log", "trace", "self-test"],
        &[],
    )?;
    let stderr = text(&output.stderr);
    let lines: Vec<&str> = stderr.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 5, "{stderr}");
    for line in lines {
        let record: Value = serde_json::from_str(line).map_err(|e| format!("{e}: {line}"))?;
        for key in ["timestamp", "level", "target"] {
            assert!(record.get(key).is_some(), "{key} in {line}");
        }
        assert!(record["fields"]["message"].is_string(), "{line}");
        let spans: Vec<&str> = record["spans"]
            .as_array()
            .map_or_default(|s| s.iter().filter_map(|s| s["name"].as_str()).collect());
        assert_eq!(
            spans,
            [
                "whisper.command",
                "whisper.self_test",
                "whisper.self_test.step"
            ],
            "{line}"
        );
    }
    Ok(())
}

#[test]
fn the_format_variable_applies() -> Result<(), String> {
    let output = run(&["self-test"], &[("WHISPER_LOG_FORMAT", "json")])?;
    let stderr = text(&output.stderr);
    assert!(stderr.lines().all(|l| l.starts_with('{')), "{stderr}");
    Ok(())
}

/// Arguments, environment, the invalid value, and a value the message suggests.
type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], &'a str, &'a str);

#[test]
fn invalid_settings_are_usage_errors_naming_the_value() -> Result<(), String> {
    let cases: [Case<'_>; 4] = [
        (&["--log", "loud", "self-test"], &[], "loud", "debug"),
        (
            &["self-test"],
            &[("WHISPER_LOG", "whisper=chatty")],
            "chatty",
            "trace",
        ),
        (&["--log-format", "xml", "self-test"], &[], "xml", "json"),
        (
            &["self-test"],
            &[("WHISPER_LOG_FORMAT", "yaml")],
            "yaml",
            "human",
        ),
    ];
    for (args, env, value, accepted) in cases {
        let output = run(args, env)?;
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert_eq!(text(&output.stdout), "");
        assert!(stderr.contains(value), "{value} in {stderr}");
        assert!(stderr.contains(accepted), "{accepted} in {stderr}");
    }
    Ok(())
}

#[test]
fn a_closed_standard_error_does_not_change_the_exit_status() -> Result<(), String> {
    for (args, status) in [
        (&["--log", "trace", "self-test"][..], 0),
        (&["--log", "trace", "self-test", "--fail", "input"][..], 65),
    ] {
        let mut child = command(args, &[])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        drop(child.stderr.take());
        let mut stdout = String::new();
        if let Some(mut out) = child.stdout.take() {
            out.read_to_string(&mut stdout).map_err(|e| e.to_string())?;
        }
        let exit = child.wait().map_err(|e| e.to_string())?;
        assert_eq!(exit.code(), Some(status), "{args:?}");
    }
    Ok(())
}

#[test]
fn the_self_test_secret_never_appears_in_any_output() -> Result<(), String> {
    let runs: [&[&str]; 4] = [
        &["--log", "trace", "self-test"],
        &["--log", "trace", "--log-format", "json", "self-test"],
        &["--log", "trace", "self-test", "--fail", "configuration"],
        &[
            "--log",
            "trace",
            "--log-format",
            "json",
            "self-test",
            "--fail",
            "internal",
        ],
    ];
    for args in runs {
        let output = run(args, &[])?;
        let all = text(&output.stdout) + &text(&output.stderr);
        assert!(all.contains("[redacted]"), "{args:?}: {all}");
        assert!(!all.contains("self-test-secret"), "{args:?}: {all}");
    }
    Ok(())
}
