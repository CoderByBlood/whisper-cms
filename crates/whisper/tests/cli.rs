//! Contract tests for the `whisper` command line (contracts/whisper-cli.md), run against the built
//! binary.

use std::process::{Command, Output};

fn whisper(args: &[&str]) -> Result<Output, String> {
    Command::new(env!("CARGO_BIN_EXE_whisper"))
        .args(args)
        .output()
        .map_err(|e| e.to_string())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_shows_usage_and_exits_zero() -> Result<(), String> {
    for flag in ["--help", "-h"] {
        let output = whisper(&[flag])?;
        let stdout = text(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert!(stdout.contains("Usage: whisper"), "{stdout}");
        assert!(stdout.contains(env!("CARGO_PKG_DESCRIPTION")), "{stdout}");
        assert!(stdout.contains("Options:"), "{stdout}");
        assert_eq!(text(&output.stderr), "", "{flag}");
    }
    Ok(())
}

#[test]
fn version_prints_the_package_version_and_exits_zero() -> Result<(), String> {
    for flag in ["--version", "-V"] {
        let output = whisper(&[flag])?;
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert_eq!(
            text(&output.stdout),
            format!("whisper {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(text(&output.stderr), "", "{flag}");
    }
    Ok(())
}

#[test]
fn no_arguments_prints_usage_to_standard_error_and_exits_two() -> Result<(), String> {
    let output = whisper(&[])?;
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(stderr.contains("Usage: whisper"), "{stderr}");
    assert!(stderr.trim_end().ends_with("try '--help'."), "{stderr}");
    Ok(())
}

#[test]
fn unknown_commands_and_options_are_usage_errors() -> Result<(), String> {
    for unknown in ["frobnicate", "--frobnicate"] {
        let output = whisper(&[unknown])?;
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{unknown}");
        assert_eq!(text(&output.stdout), "", "{unknown}");
        assert!(stderr.starts_with("error:"), "{stderr}");
        assert!(stderr.contains(unknown), "{stderr}");
        assert!(stderr.trim_end().ends_with("try '--help'."), "{stderr}");
    }
    Ok(())
}

#[test]
fn self_test_is_hidden_from_help() -> Result<(), String> {
    let stdout = text(&whisper(&["--help"])?.stdout);
    assert!(!stdout.contains("self-test"), "{stdout}");
    Ok(())
}

#[test]
fn self_test_passes_on_standard_output() -> Result<(), String> {
    let output = whisper(&["self-test"])?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "self-test passed\n");
    Ok(())
}

#[test]
fn each_failure_kind_has_its_exit_status_and_a_full_error_report() -> Result<(), String> {
    for (kind, status) in [
        ("input", 65),
        ("configuration", 78),
        ("unavailable", 69),
        ("internal", 1),
    ] {
        let output = whisper(&["self-test", "--fail", kind])?;
        assert_eq!(output.status.code(), Some(status), "{kind}");
        assert_eq!(text(&output.stdout), "", "{kind}");
        let stderr = text(&output.stderr);
        let report: Vec<&str> = stderr
            .lines()
            .filter(|l| l.starts_with("error:") || l.starts_with("caused by:"))
            .collect();
        assert_eq!(report.len(), 3, "{stderr}");
        assert_eq!(
            report.first().copied(),
            Some(format!("error: self-test failed ({kind})").as_str())
        );
        assert_eq!(
            report.get(1).copied(),
            Some("caused by: self-test step 1 could not complete")
        );
        assert!(
            report
                .get(2)
                .is_some_and(|l| l.starts_with(&format!("caused by: simulated {kind} failure"))),
            "{stderr}"
        );
    }
    Ok(())
}

#[test]
fn an_unknown_failure_kind_is_a_usage_error() -> Result<(), String> {
    let output = whisper(&["self-test", "--fail", "everything"])?;
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr.contains("everything"), "{stderr}");
    assert!(stderr.contains("input"), "{stderr}");
    Ok(())
}
