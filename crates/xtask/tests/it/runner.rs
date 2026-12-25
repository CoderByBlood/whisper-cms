//! Contract tests for running external tools through `ProcessRunner` (contracts/xtask-lib.md).

use std::path::Path;
use std::time::{Duration, Instant};

use xtask::{ProcessRunner, ToolError, ToolOutput, ToolRunner};

fn here() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn a_successful_command_returns_its_status_and_output() {
    let output = ProcessRunner
        .run("cargo", &["--version"], here())
        .expect("cargo runs");
    assert!(output.success());
    assert_eq!(output.status, 0);
    assert!(output.stdout.starts_with("cargo "), "{output:?}");
}

#[test]
fn a_failing_command_returns_its_non_zero_status_and_error_output() {
    let output = ProcessRunner
        .run("cargo", &["no-such-subcommand-for-xtask-tests"], here())
        .expect("cargo runs");
    assert!(!output.success());
    assert_ne!(output.stderr, "");
}

#[test]
fn a_missing_program_is_reported_as_not_found() {
    let error = ProcessRunner
        .run("no-such-program-for-xtask-tests", &[], here())
        .expect_err("program is missing");
    assert_eq!(
        error,
        ToolError::NotFound {
            program: "no-such-program-for-xtask-tests".into()
        }
    );
    assert!(
        error
            .to_string()
            .contains("no-such-program-for-xtask-tests")
    );
}

#[test]
fn a_program_that_cannot_start_is_reported_as_an_io_error() {
    let not_a_directory = here().join("Cargo.toml");
    let error = ProcessRunner
        .run("cargo", &["--version"], &not_a_directory)
        .expect_err("working directory is a file");
    assert!(
        matches!(&error, ToolError::Io { program, .. } if program == "cargo"),
        "{error:?}"
    );
    assert!(error.to_string().contains("could not be run"));
}

#[test]
fn combined_output_joins_standard_output_and_error() {
    let output = ToolOutput {
        status: 1,
        stdout: "out\n".into(),
        stderr: "err\n".into(),
    };
    assert_eq!(output.combined(), "out\nerr");
}

/// A command that takes half a minute.
const SLOW: (&str, &[&str]) = if cfg!(windows) {
    ("ping", &["-n", "30", "127.0.0.1"])
} else {
    ("sleep", &["30"])
};

#[test]
fn a_program_that_ends_in_time_gives_its_output_and_keeps_it() {
    let dir = crate::temp::temp_workspace("runner-within", &[]).unwrap();
    let limit = Duration::from_secs(60);
    let output = ProcessRunner
        .run_within("cargo", &["--version"], &dir, limit)
        .unwrap();
    assert!(output.success() && output.stdout.starts_with("cargo "));
    let kept = std::fs::read_to_string(dir.join("stdout.txt")).unwrap();
    assert_eq!(kept, output.stdout);
    let failed = ProcessRunner
        .run_within("cargo", &["no-such-command"], &dir, limit)
        .unwrap();
    assert!(!failed.success() && !failed.stderr.is_empty());
}

#[test]
fn a_program_that_takes_too_long_is_stopped() {
    let dir = crate::temp::temp_workspace("runner-stopped", &[]).unwrap();
    let started = Instant::now();
    let limit = Duration::from_millis(100);
    let error = ProcessRunner
        .run_within(SLOW.0, SLOW.1, &dir, limit)
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(
        error.to_string(),
        format!("`{}` was stopped after 0 seconds", SLOW.0)
    );
}

#[test]
fn a_program_that_is_not_there_cannot_be_given_a_limit() {
    let dir = crate::temp::temp_workspace("runner-missing", &[]).unwrap();
    let limit = Duration::from_secs(1);
    let run = |dir: &Path| ProcessRunner.run_within("no-such-program-here", &[], dir, limit);
    assert!(matches!(run(&dir), Err(ToolError::NotFound { .. })));
    assert!(matches!(
        run(&dir.join("missing")),
        Err(ToolError::Io { .. })
    ));
}
