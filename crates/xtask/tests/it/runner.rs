//! Contract tests for running external tools through `ProcessRunner` (contracts/xtask-lib.md).

use std::path::Path;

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
