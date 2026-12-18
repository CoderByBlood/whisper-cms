//! Contract tests for `check` and the external-tool guardrails, using a fake `ToolRunner`
//! (contracts/xtask-lib.md, contracts/xtask-cli.md, research R3, R7, R11, R12).

use crate::fixtures;
use crate::temp;

use std::path::Path;

use xtask::{
    Finding, GuardrailName, Outcome, Report, ToolError, ToolOutput, ToolRunner, check, check_with,
};

use fixtures::fixture;
use temp::temp_workspace;

/// Answers every command with a function of the program and its arguments.
struct FakeRunner(fn(&str, &[&str]) -> Result<ToolOutput, ToolError>);

impl ToolRunner for FakeRunner {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        (self.0)(program, args)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "fake runners return this directly as their answer"
)]
fn output(status: i32, stdout: &str, stderr: &str) -> Result<ToolOutput, ToolError> {
    let output = ToolOutput {
        status,
        stdout: stdout.into(),
        stderr: stderr.into(),
    };
    Ok(output)
}

/// A healthy machine: every tool is installed at a supported version and every command succeeds.
fn healthy(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    match (program, args) {
        ("rustc", ["--version"]) => output(0, "rustc 1.100.1 (20ddd0171 2026-11-25)\n", ""),
        ("cargo", ["llvm-cov", "--version"]) => output(0, "cargo-llvm-cov 0.9.4\n", ""),
        ("cargo", ["nextest", "--version"]) => output(
            0,
            "cargo-nextest 0.9.111 (342aa1788 2025-11-04)\nrelease: 0.9.111\n",
            "",
        ),
        ("cargo", ["deny", "--version"]) => output(0, "cargo-deny 0.22.3\n", ""),
        ("cargo", ["audit", "--version"]) => output(0, "cargo-audit-audit 0.23.0\n", ""),
        _ => output(0, "", ""),
    }
}

const TOOL_GUARDRAILS: [GuardrailName; 9] = [
    GuardrailName::Toolchain,
    GuardrailName::Fmt,
    GuardrailName::Clippy,
    GuardrailName::Tests,
    GuardrailName::Doctests,
    GuardrailName::Coverage,
    GuardrailName::Timing,
    GuardrailName::Deny,
    GuardrailName::Audit,
];

fn outcome_of(report: &Report, name: GuardrailName) -> Option<&Outcome> {
    report
        .results()
        .iter()
        .find(|r| r.name == name)
        .map(|r| &r.outcome)
}

fn messages(outcome: Option<&Outcome>) -> String {
    match outcome {
        Some(Outcome::Failed(findings)) => findings
            .iter()
            .map(|f| format!("{}|{}|{}", f.rule, f.location, f.message))
            .collect::<Vec<_>>()
            .join("\n"),
        other => format!("not a failure: {other:?}"),
    }
}

#[test]
fn every_tool_guardrail_passes_on_a_healthy_machine() {
    let report = check(&fixture("minimal"), &TOOL_GUARDRAILS, &FakeRunner(healthy));
    assert!(report.passed(), "{}", report.render());
    let names: Vec<GuardrailName> = report.results().iter().map(|r| r.name).collect();
    assert_eq!(names, TOOL_GUARDRAILS.to_vec());
}

#[test]
fn guardrails_run_once_each_in_contract_order_whatever_the_selection_order() {
    let report = check(
        &fixture("minimal"),
        &[
            GuardrailName::Fmt,
            GuardrailName::Toolchain,
            GuardrailName::Fmt,
        ],
        &FakeRunner(healthy),
    );
    let names: Vec<GuardrailName> = report.results().iter().map(|r| r.name).collect();
    assert_eq!(names, vec![GuardrailName::Toolchain, GuardrailName::Fmt]);
}

#[test]
fn a_failure_does_not_stop_the_run_and_reports_the_tool_output() {
    fn fmt_fails(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["fmt", "--all", "--check"] => output(1, "Diff in crates/domain/src/lib.rs:3\n", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &TOOL_GUARDRAILS,
        &FakeRunner(fmt_fails),
    );
    assert!(!report.passed());
    let fmt = messages(outcome_of(&report, GuardrailName::Fmt));
    assert!(fmt.contains("cargo fmt --all --check"), "{fmt}");
    assert!(fmt.contains("Diff in crates/domain/src/lib.rs:3"), "{fmt}");
    assert_eq!(report.results().len(), TOOL_GUARDRAILS.len());
    assert_eq!(
        outcome_of(&report, GuardrailName::Clippy),
        Some(&Outcome::Passed)
    );
}

#[test]
fn a_tool_that_fails_silently_reports_its_exit_status() {
    fn silent(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["test", "--workspace", "--doc", ..] => output(3, "", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Doctests],
        &FakeRunner(silent),
    );
    let doctests = messages(outcome_of(&report, GuardrailName::Doctests));
    assert!(
        doctests.contains("exited with status 3 and printed nothing"),
        "{doctests}"
    );
}

#[test]
fn clippy_failures_report_the_lint_and_its_location() {
    fn clippy_fails(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["clippy", "--workspace", ..] => output(
                101,
                "",
                "error: used `unwrap()` on a `Result` value\n --> crates/domain/src/lib.rs:7:5\n",
            ),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Clippy],
        &FakeRunner(clippy_fails),
    );
    let clippy = messages(outcome_of(&report, GuardrailName::Clippy));
    assert!(clippy.contains("crates/domain/src/lib.rs:7:5"), "{clippy}");
}

#[test]
fn a_missing_tool_fails_with_its_install_command() {
    fn deny_missing(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["deny", ..] => output(101, "", "error: no such command: `deny`\n"),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Deny],
        &FakeRunner(deny_missing),
    );
    let deny = messages(outcome_of(&report, GuardrailName::Deny));
    assert!(deny.contains("cargo install --locked cargo-deny"), "{deny}");
}

#[test]
fn a_tool_older_than_required_fails_with_the_required_version() {
    fn old_llvm_cov(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["llvm-cov", "--version"] => output(0, "cargo-llvm-cov 0.8.9\n", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Tests],
        &FakeRunner(old_llvm_cov),
    );
    let tests = messages(outcome_of(&report, GuardrailName::Tests));
    assert!(
        tests.contains("0.8.9") && tests.contains("0.9.0"),
        "{tests}"
    );
}

#[test]
fn a_tool_version_that_cannot_be_read_is_a_failure() {
    fn odd_version(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["audit", "--version"] => output(0, "cargo-audit (unknown)\n", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Audit],
        &FakeRunner(odd_version),
    );
    let audit = messages(outcome_of(&report, GuardrailName::Audit));
    assert!(audit.contains("could not read the version"), "{audit}");
}

#[test]
fn a_missing_cargo_fails_every_tool_guardrail() {
    fn nothing_installed(program: &str, _args: &[&str]) -> Result<ToolOutput, ToolError> {
        Err(ToolError::NotFound {
            program: program.into(),
        })
    }
    let report = check(
        &fixture("minimal"),
        &TOOL_GUARDRAILS,
        &FakeRunner(nothing_installed),
    );
    assert!(
        report
            .results()
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Failed(_))),
        "{}",
        report.render()
    );
}

#[test]
fn a_tool_that_disappears_after_its_version_check_is_a_failure() {
    fn vanishes(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            [_, "--version"] => healthy(program, args),
            _ => Err(ToolError::Io {
                program: program.into(),
                message: "gone".into(),
            }),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Clippy],
        &FakeRunner(vanishes),
    );
    let clippy = messages(outcome_of(&report, GuardrailName::Clippy));
    assert!(clippy.contains("gone"), "{clippy}");
}

#[test]
fn the_toolchain_must_be_the_pinned_release() {
    fn old_rustc(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "rustc" => output(0, "rustc 1.91.0 (f8297e351 2025-10-28)\n", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Toolchain],
        &FakeRunner(old_rustc),
    );
    let toolchain = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(
        toolchain.contains("1.91.0") && toolchain.contains("1.100.1"),
        "{toolchain}"
    );
}

#[test]
fn the_toolchain_guardrail_fails_when_rustc_prints_no_version() {
    fn silent_rustc(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "rustc" => output(0, "", ""),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Toolchain],
        &FakeRunner(silent_rustc),
    );
    let toolchain = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(toolchain.contains("1.100.1"), "{toolchain}");
}

#[test]
fn the_toolchain_guardrail_fails_when_rustc_cannot_run() {
    fn no_rustc(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "rustc" => Err(ToolError::NotFound {
                program: "rustc".into(),
            }),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Toolchain],
        &FakeRunner(no_rustc),
    );
    let toolchain = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(toolchain.contains("rustc"), "{toolchain}");
}

#[test]
fn the_toolchain_guardrail_fails_without_a_usable_pin() -> Result<(), String> {
    let cases: [(&str, &[u8]); 3] = [
        ("toolchain-missing", b"" as &[u8]),
        ("toolchain-invalid", b"[toolchain\n"),
        ("toolchain-unpinned", b"[toolchain]\nchannel = \"stable\"\n"),
    ];
    for (name, contents) in cases {
        let files: Vec<(&str, &[u8])> = if contents.is_empty() {
            Vec::new()
        } else {
            vec![("rust-toolchain.toml", contents)]
        };
        let root = temp_workspace(name, &files)?;
        let report = check(&root, &[GuardrailName::Toolchain], &FakeRunner(healthy));
        let toolchain = messages(outcome_of(&report, GuardrailName::Toolchain));
        assert!(
            toolchain.contains("rust-toolchain.toml"),
            "{name}: {toolchain}"
        );
    }
    Ok(())
}

#[test]
fn coverage_below_the_threshold_fails_with_the_uncovered_locations() {
    fn low_coverage(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["llvm-cov", "report" | "nextest", ..] if args.contains(&"--fail-under-lines") => {
                output(
                    1,
                    "crates/xtask/src/lib.rs: 12, 13\n",
                    "error: lines coverage 97.50% is less than 100%\n",
                )
            }
            _ => healthy(program, args),
        }
    }
    for selection in [
        &[GuardrailName::Coverage][..],
        &[GuardrailName::Tests, GuardrailName::Coverage][..],
    ] {
        let report = check(&fixture("minimal"), selection, &FakeRunner(low_coverage));
        let coverage = messages(outcome_of(&report, GuardrailName::Coverage));
        assert!(
            coverage.contains("crates/xtask/src/lib.rs: 12, 13"),
            "{coverage}"
        );
        assert!(coverage.contains("97.50%"), "{coverage}");
    }
}

#[test]
fn a_failing_test_run_fails_the_tests_guardrail() {
    fn tests_fail(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["llvm-cov", "nextest", ..] => output(
                100,
                "",
                "    PASS [   0.004s] (1/2) a::it fine\n    FAIL [   0.004s] (2/2) a::it broken\n\
                 Summary 2 tests run: 1 failed\n",
            ),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Tests],
        &FakeRunner(tests_fail),
    );
    let tests = messages(outcome_of(&report, GuardrailName::Tests));
    assert!(tests.contains("1 failed"), "{tests}");
    assert!(tests.contains("a::it broken"), "{tests}");
    assert!(!tests.contains("a::it fine"), "{tests}");
}

#[test]
fn the_test_guardrails_need_nextest() {
    fn no_nextest(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["nextest", ..] => output(101, "", "error: no such command: `nextest`\n"),
            _ => healthy(program, args),
        }
    }
    let names = [
        GuardrailName::Tests,
        GuardrailName::Coverage,
        GuardrailName::Timing,
    ];
    for name in names {
        let report = check(&fixture("minimal"), &[name], &FakeRunner(no_nextest));
        let message = messages(outcome_of(&report, name));
        assert!(
            message.contains("cargo install --locked cargo-nextest"),
            "{message}"
        );
    }
}

#[test]
fn passing_tests_report_the_slowest_of_them_slowest_first() {
    fn timed(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["llvm-cov", "nextest", ..] | ["nextest", "run", ..] => output(
                0,
                "",
                "    Finished `test` profile\n\
                 \x20       PASS [   0.004s] (1/7) a::it one\n\
                 \x20       SLOW [> 60.000s] (   ) a::it slow\n\
                 \x20       PASS [  61.250s] (2/7) a::it slow\n\
                 \x20       PASS [   9.000s] a::it without_a_count\n\
                 \x20       PASS [  10.500s] (4/7) a::it three\n\
                 \x20       PASS [   1.000s] (5/7) a::it four\n\
                 \x20       PASS [   2.000s] (6/7) a::it five\n\
                 \x20       PASS [ unknown] (7/7) a::it six\n\
                 \x20    Summary [  62.000s] 7 tests run: 7 passed\n",
            ),
            _ => healthy(program, args),
        }
    }
    for name in [GuardrailName::Tests, GuardrailName::Timing] {
        let report = check(&fixture("minimal"), &[name], &FakeRunner(timed));
        assert!(report.passed());
        let rendered = report.render();
        let lines: Vec<&str> = rendered.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                "      slowest tests:",
                "          61.2s  a::it slow",
                "          10.5s  a::it three",
                "           9.0s  a::it without_a_count",
                "           2.0s  a::it five",
                "           1.0s  a::it four",
                "1 passed, 0 failed, 0 not applicable",
            ],
            "{name}"
        );
    }
}

#[test]
fn a_failing_timing_test_fails_the_timing_guardrail() {
    fn too_slow(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["nextest", "run", ..] => output(100, "", "lookups took 12ms at p95\n"),
            _ => healthy(program, args),
        }
    }
    let selected = [GuardrailName::Timing];
    let report = check(&fixture("minimal"), &selected, &FakeRunner(too_slow));
    let timing = messages(outcome_of(&report, GuardrailName::Timing));
    assert!(timing.contains("12ms at p95"), "{timing}");
    assert!(timing.contains("--release"), "{timing}");
}

#[test]
fn an_advisory_database_that_cannot_be_fetched_is_a_failure_that_says_so() {
    fn offline(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["deny", "check"] | ["audit"] => output(
                1,
                "",
                "error: failed to fetch advisory database: network unreachable\n",
            ),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Deny, GuardrailName::Audit],
        &FakeRunner(offline),
    );
    for name in [GuardrailName::Deny, GuardrailName::Audit] {
        let message = messages(outcome_of(&report, name));
        assert!(message.contains("could not be updated"), "{message}");
    }
}

#[test]
fn a_policy_violation_reports_the_tool_output_without_blaming_the_network() {
    fn licence(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["deny", "check"] => output(1, "", "error[rejected]: license GPL-3.0 is not allowed\n"),
            _ => healthy(program, args),
        }
    }
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Deny],
        &FakeRunner(licence),
    );
    let deny = messages(outcome_of(&report, GuardrailName::Deny));
    assert!(deny.contains("GPL-3.0"), "{deny}");
    assert!(!deny.contains("could not be updated"), "{deny}");
}

#[test]
fn miri_is_not_applicable_without_unsafe_entries() -> Result<(), String> {
    let root = temp_workspace("miri-none", &[("allowlist.toml", b"# no entries\n")])?;
    let report = check(&root, &[GuardrailName::Miri], &FakeRunner(healthy));
    assert!(
        matches!(
            outcome_of(&report, GuardrailName::Miri),
            Some(Outcome::NotApplicable(reason)) if reason.contains("[[unsafe]]")
        ),
        "{}",
        report.render()
    );
    assert!(report.passed());
    Ok(())
}

#[test]
fn miri_fails_when_the_allowlist_cannot_be_read() {
    let report = check(
        &fixture("minimal"),
        &[GuardrailName::Miri],
        &FakeRunner(healthy),
    );
    let miri = messages(outcome_of(&report, GuardrailName::Miri));
    assert!(miri.contains("allowlist.toml"), "{miri}");
}

#[test]
fn an_invalid_banned_list_fails_the_dependency_graph_guardrail() {
    let report = check_with(
        &fixture("clean"),
        &[GuardrailName::DependencyGraph],
        &FakeRunner(healthy),
        "[[crate]\n",
        |_| (),
    );
    assert!(!report.passed());
}

#[test]
fn findings_from_guardrails_carry_rule_location_and_message() {
    let finding = Finding::new("rule", "location", "message");
    assert_eq!(
        (
            finding.rule.as_str(),
            finding.location.as_str(),
            finding.message.as_str()
        ),
        ("rule", "location", "message")
    );
}
