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
