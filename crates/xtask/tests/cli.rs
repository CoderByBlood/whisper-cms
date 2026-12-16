//! Contract tests for the `cargo xtask` command line (contracts/xtask-cli.md), run against the
//! built binary so they also cover `main` and the real tool runner.

#[path = "support/fixtures.rs"]
mod fixtures;

use std::process::{Command, Output};

use fixtures::fixture;

fn xtask(args: &[&str]) -> Result<Output, String> {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .output()
        .map_err(|e| e.to_string())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_and_version_exit_zero() -> Result<(), String> {
    for flag in ["--help", "-h", "--version", "-V"] {
        let output = xtask(&[flag])?;
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert!(!output.stdout.is_empty(), "{flag}");
    }
    let help = text(&xtask(&["check", "--help"])?.stdout);
    assert!(
        help.contains("--only") && help.contains("--workspace"),
        "{help}"
    );
    Ok(())
}

#[test]
fn usage_errors_exit_two() -> Result<(), String> {
    for args in [
        &["--no-such-option"][..],
        &["no-such-command"][..],
        &["check", "--only", "no-such-guardrail"][..],
        &[][..],
    ] {
        let output = xtask(args)?;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
    Ok(())
}

#[test]
fn a_passing_check_exits_zero_and_prints_a_pass_line() -> Result<(), String> {
    let workspace = fixture("minimal");
    let workspace = workspace.to_str().ok_or("fixture path is not UTF-8")?;
    let output = xtask(&["check", "--only", "toolchain", "--workspace", workspace])?;
    let stdout = text(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{stdout}{}",
        text(&output.stderr)
    );
    assert!(stdout.starts_with("PASS  toolchain"), "{stdout}");
    assert!(
        stdout.ends_with("1 passed, 0 failed, 0 not applicable\n"),
        "{stdout}"
    );
    Ok(())
}

#[test]
fn a_failing_check_exits_one() -> Result<(), String> {
    let workspace = fixture("vendor");
    let workspace = workspace.to_str().ok_or("fixture path is not UTF-8")?;
    let output = xtask(&["check", "--only", "toolchain", "--workspace", workspace])?;
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stdout));
    assert!(text(&output.stdout).starts_with("FAIL  toolchain"));
    Ok(())
}

#[test]
fn a_workspace_that_does_not_exist_is_a_usage_error() -> Result<(), String> {
    let output = xtask(&["check", "--workspace", "/no/such/workspace/for/xtask"])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("/no/such/workspace/for/xtask"));
    Ok(())
}

#[test]
fn the_default_workspace_is_this_repository() -> Result<(), String> {
    let output = xtask(&["check", "--only", "toolchain"])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stdout));
    assert!(text(&output.stdout).starts_with("PASS  toolchain"));
    Ok(())
}

#[test]
fn without_only_every_guardrail_runs_and_reports() -> Result<(), String> {
    // An empty directory outside any Cargo workspace makes every guardrail fail quickly.
    let empty = std::env::temp_dir().join(format!("xtask-cli-empty-{}", std::process::id()));
    std::fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    let workspace = empty.to_str().ok_or("temporary path is not UTF-8")?;
    let output = xtask(&["check", "--workspace", workspace])?;
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    let names: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.starts_with(' '))
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    assert_eq!(
        names,
        vec![
            "toolchain",
            "fmt",
            "clippy",
            "tests",
            "doctests",
            "coverage",
            "dependency-graph",
            "allowlist",
            "source-rules",
            "deny",
            "audit",
            "miri",
            "passed,"
        ],
        "{stdout}"
    );
    Ok(())
}
