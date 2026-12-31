//! Contract tests for the `cargo xtask` command line (contracts/xtask-cli.md), run against the
//! built binary so they also cover `main` and the real tool runner.

use crate::fixtures;
use crate::temp;

use std::process::{Command, Output};

use fixtures::fixture;
use temp::temp_workspace;

fn xtask(args: &[&str]) -> Result<Output, String> {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        // No test here may reach a machine that somebody has.
        .env_remove("REFERENCE_MACHINE")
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
        ["--only", "--except", "--part", "--workspace"]
            .iter()
            .all(|option| help.contains(option)),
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
        &["check", "--except", "no-such-guardrail"][..],
        &["check", "--only", "fmt", "--except", "performance"][..],
        &["check", "--only", "tests", "--part", "3/2"][..],
        &["check", "--only", "tests", "coverage", "--part", "1/2"][..],
        &["check", "--part", "1/2"][..],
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
            "performance",
            "benchmarks",
            "mobile-android",
            "mobile-ios",
            "dependency-graph",
            "allowlist",
            "source-rules",
            "deny",
            "audit",
            "miri",
            "accessibility",
            "passed,"
        ],
        "{stdout}"
    );
    Ok(())
}

#[test]
fn except_runs_every_other_guardrail() -> Result<(), String> {
    let dir = scratch("except")?;
    let workspace = dir.to_str().ok_or("temporary path is not UTF-8")?;
    let output = xtask(&[
        "check",
        "--workspace",
        workspace,
        "--except",
        "performance",
        "--except",
        "fmt",
    ])?;
    let stdout = text(&output.stdout);
    let ran = |name: &str| {
        stdout
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(name))
    };
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(ran("tests") && ran("miri"), "{stdout}");
    assert!(!ran("performance") && !ran("fmt"), "{stdout}");
    Ok(())
}

fn scratch(name: &str) -> Result<std::path::PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("xtask-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[test]
fn coverage_export_without_coverage_data_exits_one() -> Result<(), String> {
    let dir = scratch("export")?;
    let workspace = dir.to_str().ok_or("temporary path is not UTF-8")?;
    let output_file = dir.join("out.json");
    let output_file = output_file.to_str().ok_or("temporary path is not UTF-8")?;
    let output = xtask(&[
        "coverage",
        "export",
        "--output",
        output_file,
        "--workspace",
        workspace,
    ])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("cargo xtask check"),
        "{}",
        text(&output.stderr)
    );
    Ok(())
}

#[test]
fn coverage_merge_exits_zero_when_complete_and_one_otherwise() -> Result<(), String> {
    let dir = scratch("merge")?;
    let region =
        r#"{"path":"crates/x/src/lib.rs","start":[1,1],"end":[1,9],"function_entry":true,"count":"#;
    let full = dir.join("full.json");
    let partial = dir.join("partial.json");
    std::fs::write(
        &full,
        format!(r#"{{"format":1,"platform":"linux","regions":[{region}1}}]}}"#),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        &partial,
        format!(r#"{{"format":1,"platform":"linux","regions":[{region}0}}]}}"#),
    )
    .map_err(|e| e.to_string())?;
    let path = |p: &std::path::Path| p.to_str().map(str::to_owned).ok_or("not UTF-8");
    let complete = xtask(&["coverage", "merge", &path(&full)?])?;
    assert_eq!(
        complete.status.code(),
        Some(0),
        "{}",
        text(&complete.stderr)
    );
    assert!(text(&complete.stdout).contains("regions    1/1 100.00 %"));
    let incomplete = xtask(&["coverage", "merge", &path(&full)?, &path(&partial)?])?;
    assert_eq!(
        incomplete.status.code(),
        Some(0),
        "the full export covers the region"
    );
    let alone = xtask(&["coverage", "merge", &path(&partial)?])?;
    assert_eq!(alone.status.code(), Some(1));
    assert!(text(&alone.stderr).contains("uncovered  crates/x/src/lib.rs:1:1"));
    assert_eq!(xtask(&["coverage", "merge"])?.status.code(), Some(2));
    Ok(())
}

#[test]
fn scheduled_jobs_report_findings_and_failures_with_exit_one() -> Result<(), String> {
    let dir = scratch("scheduled")?;
    let workspace = dir.to_str().ok_or("temporary path is not UTF-8")?;
    for job in [
        &["scheduled", "audit", "--dry-run"][..],
        &["scheduled", "mutants", "--quarter", "1", "--parts", "2"],
        &["mutants", "--quarter", "1", "--part", "1/2"],
    ] {
        let output = xtask(&[job, &["--workspace", workspace]].concat())?;
        assert_eq!(
            output.status.code(),
            Some(1),
            "{job:?}: {}",
            text(&output.stdout)
        );
        assert!(!output.stderr.is_empty(), "{job:?}");
    }
    for wrong in [
        &["scheduled", "nightly"][..],
        &["scheduled", "mutants", "--quarter", "1"],
        &["scheduled", "mutants", "--quarter", "1", "--parts", "0"],
        &["mutants", "--quarter", "5", "--part", "1/2"],
        &["mutants", "--quarter", "1"],
    ] {
        assert_eq!(xtask(wrong)?.status.code(), Some(2), "{wrong:?}");
    }
    Ok(())
}

#[test]
fn required_checks_with_a_missing_file_exit_one() -> Result<(), String> {
    for action in ["show", "apply"] {
        let output = xtask(&[
            "required-checks",
            action,
            "--dry-run",
            "--file",
            "no-such-file.toml",
        ])?;
        assert_eq!(output.status.code(), Some(1), "{action}");
        assert!(
            text(&output.stderr).contains("no-such-file.toml"),
            "{action}"
        );
    }
    assert_eq!(
        xtask(&["required-checks", "remove"])?.status.code(),
        Some(2)
    );
    Ok(())
}

/// A benchmark program that does nothing, in a package named as the real one.
const PROGRAM: &str = r#"fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--describe") => println!("[{{\"name\": \"a/b\", \"rounds\": 1}}]"),
        Some("--time") => println!("[{{\"name\": \"a/b\", \"nanoseconds\": 2.5}}]"),
        _ => {}
    }
}
"#;

#[test]
fn benchmarks_are_built_and_timed() -> Result<(), String> {
    let manifest = "[package]\nname = \"whisper\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
                    [lib]\npath = \"lib.rs\"\n\
                    [[test]]\nname = \"benchmarks\"\npath = \"main.rs\"\nharness = false\n\
                    [workspace]\n";
    let lock = "version = 4\n\n[[package]]\nname = \"whisper\"\nversion = \"0.0.0\"\n";
    let files = [
        ("Cargo.toml", manifest.as_bytes()),
        ("Cargo.lock", lock.as_bytes()),
        ("lib.rs", b"".as_slice()),
        ("main.rs", PROGRAM.as_bytes()),
    ];
    let root = temp_workspace("cli-benchmarks", &files)?;
    let workspace = root.to_str().ok_or("temporary path is not UTF-8")?;
    let timed = xtask(&["benchmarks", "--workspace", workspace, "a"])?;
    assert_eq!(timed.status.code(), Some(0), "{}", text(&timed.stderr));
    assert_eq!(
        text(&timed.stdout),
        "benchmark     time\na/b        2.50 ns\n"
    );
    let unknown = xtask(&["benchmarks", "--workspace", workspace, "c"])?;
    assert_eq!(unknown.status.code(), Some(2));
    assert!(
        text(&unknown.stderr).contains("a/b"),
        "{}",
        text(&unknown.stderr)
    );
    std::fs::remove_file(root.join("main.rs")).map_err(|error| error.to_string())?;
    let broken = xtask(&["benchmarks", "--workspace", workspace])?;
    assert_eq!(broken.status.code(), Some(1), "{}", text(&broken.stderr));
    Ok(())
}

/// specs/032-default-theme contracts/whisper-cli.md: in a folder without a theme, both say what is missing.
#[test]
fn the_default_theme_is_made_and_checked_in_the_workspace_that_is_named() -> Result<(), String> {
    let dir = scratch("default-theme")?;
    let workspace = dir.to_str().ok_or("temporary path is not UTF-8")?;
    for (action, missing) in [("check", "publisher.pub"), ("build", "npm")] {
        let output = xtask(&["default-theme", action, "--workspace", workspace])?;
        assert_eq!(output.status.code(), Some(1), "{action}");
        let told = text(&output.stderr);
        assert!(told.contains(missing), "{action}: {told}");
    }
    Ok(())
}

#[test]
fn reference_tests_need_a_machine_and_what_they_found_is_reported() -> Result<(), String> {
    let dir = scratch("reference")?;
    let workspace = dir.to_str().ok_or("temporary path is not UTF-8")?;
    let output = xtask(&["reference", "--workspace", workspace])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("REFERENCE_MACHINE"));
    let output = xtask(&[
        "scheduled",
        "reference",
        "--dry-run",
        "--workspace",
        workspace,
    ])?;
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("open a new issue labelled `scheduled-reference`"),
        "{stderr}"
    );
    Ok(())
}
