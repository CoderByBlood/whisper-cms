//! Contract tests for `check` and the external-tool guardrails, using a fake `ToolRunner`
//! (contracts/xtask-lib.md, contracts/xtask-cli.md, research R3, R7, R11, R12).

use std::path::Path;

use fixtures::fixture;
use temp::temp_workspace;
use xtask::{
    Finding, GuardrailName, Outcome, Part, Report, ToolError, ToolOutput, ToolRunner, check,
    check_with,
};

use crate::locked::locked;
use crate::{fixtures, temp};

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
    GuardrailName::Performance,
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
        GuardrailName::Performance,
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
    for name in [GuardrailName::Tests, GuardrailName::Performance] {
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

/// Under the profile `performance`, `cargo nextest` tells of each test that passed once more at the end, with what it printed,
/// and there says `SLOW` of one that took over a minute.
#[test]
fn passing_tests_report_what_they_measured_and_each_of_them_once() {
    fn measured(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["nextest", "run", ..] => output(
                0,
                "",
                "    Finished `release` profile\n\
                 \x20       PASS [   2.000s] (1/2) a::it feeds\n\
                 \x20       PASS [   1.000s] (2/3) a::it silent\n\
                 \x20       SLOW [> 60.000s] (───) a::it slow\n\
                 \x20       PASS [  71.000s] (3/3) a::it slow\n\
                 ────────────\n\
                 \x20    Summary [  74.000s] 3 tests run: 3 passed (1 slow)\n\
                 \x20       PASS [   2.000s] (1/2) a::it feeds\n\
                 \x20 stdout ───\n\
                 \n\
                 \x20   running 1 test\n\
                 \x20   95 % within 3 ms\n\
                 \x20   6.1 % longer\n\
                 \x20   test feeds ... ok\n\
                 \n\
                 \x20   test result: ok. 1 passed; 0 failed\n\
                 \n\
                 \x20       PASS [   1.000s] (2/2) a::it silent\n\
                 \x20 stdout ───\n\
                 \n\
                 \x20   running 1 test\n\
                 \x20   test silent ... ok\n\
                 \n\
                 \x20   test result: ok. 1 passed; 0 failed\n\
                 \n\
                 \x20       SLOW [  71.000s] (3/3) a::it slow\n\
                 \x20 stdout ───\n\
                 \n\
                 \x20   running 1 test\n\
                 \x20   rebuilt in 2 s\n\
                 \x20   test slow ... ok\n",
            ),
            _ => healthy(program, args),
        }
    }
    let release = GuardrailName::Performance;
    let report = check(&fixture("minimal"), &[release], &FakeRunner(measured));
    let rendered = report.render();
    let lines: Vec<&str> = rendered.lines().skip(1).collect();
    assert_eq!(
        lines,
        [
            "      slowest tests:",
            "          71.0s  a::it slow",
            "           2.0s  a::it feeds",
            "           1.0s  a::it silent",
            "      measured:",
            "        a::it feeds: 95 % within 3 ms",
            "        a::it feeds: 6.1 % longer",
            "        a::it slow: rebuilt in 2 s",
            "1 passed, 0 failed, 0 not applicable",
        ]
    );
}

/// Answers as a healthy machine, and fails a run of tests by naming how it was called.
fn told(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    match args {
        ["llvm-cov", "nextest", ..] | ["nextest", "run", ..] => output(1, "", &args.join(" ")),
        _ => healthy(program, args),
    }
}

#[test]
fn a_part_of_the_tests_is_run_alone() {
    let run = |name, part: Option<&str>| {
        let part = part.map(|part| part.parse::<Part>().unwrap());
        let root = fixture("minimal");
        let report = check_with(&root, &[name], part, &FakeRunner(told), "", |_| ());
        messages(outcome_of(&report, name))
    };
    for name in [GuardrailName::Tests, GuardrailName::Performance] {
        let part = run(name, Some("2/3"));
        assert!(part.contains("--partition=hash:2/3"), "{part}");
        let whole = run(name, None);
        assert!(!whole.contains("--partition"), "{whole}");
    }
    let release = run(GuardrailName::Performance, None);
    assert!(release.contains("--test it "), "{release}");
}

#[test]
fn a_part_is_one_of_those_there_are() {
    for part in ["1/1", "1/4", "4/4"] {
        assert_eq!(part.parse::<Part>().unwrap().to_string(), part);
    }
    for wrong in ["", "1", "0/2", "3/2", "0/0", "a/2", "1/b", "1/2/3", "-1/2"] {
        let refused = wrong.parse::<Part>().unwrap_err();
        assert!(
            refused.contains("2/3") && refused.contains(wrong),
            "{refused}"
        );
    }
}

/// The names of the modules with tests that need a release build, or what they end with: the types of tests
/// (constitution, Types of tests).
const TYPES: [&str; 3] = ["functional", "performance", "reference"];

/// Whether a module `name` has tests that need a release build, as `.config/nextest.toml` selects them.
fn needs_release(name: &str) -> bool {
    TYPES.iter().any(|kind| {
        name.strip_suffix(kind)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('_'))
    })
}

/// Whether `text` declares such a module.
fn declares_one(text: &str) -> bool {
    text.lines().any(|line| {
        let name = line.trim_start().strip_prefix("mod ");
        name.is_some_and(|name| needs_release(name.trim_end_matches([' ', '{', ';'])))
    })
}

/// The `performance` guardrail builds only the binaries named `it`, so a test elsewhere that needs a release build would
/// never run.
#[test]
fn every_test_that_needs_a_release_build_is_in_the_binary_that_is_run() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut others = 0;
    for tests in std::fs::read_dir(crates).unwrap() {
        let Ok(files) = std::fs::read_dir(tests.unwrap().path().join("tests")) else {
            continue;
        };
        for file in files
            .map(|file| file.unwrap().path())
            .filter(|file| file.is_file())
        {
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(
                !declares_one(&text),
                "{} has a test that needs a release build",
                file.display()
            );
            others += 1;
        }
    }
    assert!(others > 0, "no binary was looked at");
}

/// The path of the module that `line` declares, below the folder of its `main.rs`, whose line before is `before`.
fn module(before: &str, line: &str) -> Option<String> {
    let name = line.strip_prefix("mod ")?.strip_suffix(';')?;
    let path = before.strip_prefix("#[path = \"");
    let path = path.and_then(|path| path.strip_suffix("\"]"));
    Some(path.map_or_else(|| name.to_owned(), |path| path.replace(".rs", "")))
}

/// Everything in the module at `path`: its file, and those of the modules within it.
fn whole(path: &Path) -> String {
    let own = std::fs::read_to_string(path.with_extension("rs")).unwrap_or_default();
    let within = std::fs::read_dir(path).into_iter().flatten().flatten();
    within.fold(own, |all, file| {
        all + &whole(&file.path().with_extension(""))
    })
}

/// A release build leaves out test modules under `cfg(debug_assertions)`, so a test in one that needs this
/// build would never run, and nobody would see it.
#[test]
fn no_test_that_needs_a_release_build_is_left_out_of_it() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut left_out = 0;
    for one in std::fs::read_dir(crates).unwrap() {
        let folder = one.unwrap().path().join("tests/it");
        let main = std::fs::read_to_string(folder.join("main.rs")).unwrap_or_default();
        let lines: Vec<&str> = main.lines().collect();
        for (at, _) in lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.starts_with("#[cfg(debug_assertions)]"))
        {
            let next = &lines[at + 1..];
            let declared = module("", next[0]).or_else(|| module(next[0], next[1]));
            let path = folder.join(declared.unwrap());
            let text = whole(&path);
            assert_ne!(text, "", "{} is empty", path.display());
            let named = path
                .file_name()
                .is_some_and(|name| needs_release(&name.to_string_lossy()));
            let wrong = named || declares_one(&text);
            assert!(
                !wrong,
                "{} has a test that needs a release build",
                path.display()
            );
            left_out += 1;
        }
    }
    assert!(left_out > 0, "no module was looked at");
}

#[test]
fn a_failing_performance_test_fails_its_guardrail() {
    fn too_slow(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match args {
            ["nextest", "run", ..] => output(100, "", "lookups took 12ms at p95\n"),
            _ => healthy(program, args),
        }
    }
    let selected = [GuardrailName::Performance];
    let report = check(&fixture("minimal"), &selected, &FakeRunner(too_slow));
    let release = messages(outcome_of(&report, GuardrailName::Performance));
    assert!(release.contains("12ms at p95"), "{release}");
    assert!(release.contains("--release"), "{release}");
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
        None,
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

/// A workspace that builds plugins in both SDK languages (specs/024-extension-sdk research R19):
/// the AssemblyScript SDK, its fixtures' lock file, and the WebAssembly target in the pin.
fn sdk_workspace(name: &str) -> Result<std::path::PathBuf, String> {
    temp_workspace(
        name,
        &[
            (
                "rust-toolchain.toml",
                b"[toolchain]\nchannel = \"1.100.1\"\ntargets = [\"wasm32-unknown-unknown\"]\n",
            ),
            ("sdk/assemblyscript/assembly/index.ts", b"\n"),
            (
                "crates/whisper/tests/fixtures/sdk/assemblyscript/package-lock.json",
                b"{}\n",
            ),
        ],
    )
}

/// The SDK's tools are present: Node.js 24 and the WebAssembly target.
fn sdk_healthy(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
    match (program, args) {
        ("node", ["--version"]) => output(0, "v24.11.0\n", ""),
        ("rustup", ["target", "list", "--installed"]) => {
            output(0, "aarch64-apple-darwin\nwasm32-unknown-unknown\n", "")
        }
        _ => healthy(program, args),
    }
}

/// `npm` as `Command` finds it on this platform.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

#[test]
fn the_toolchain_guardrail_needs_node_and_the_wasm_target_for_the_sdks() -> Result<(), String> {
    fn old_node(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match (program, args) {
            ("node", ["--version"]) => output(0, "v22.4.0\n", ""),
            ("rustup", _) => output(0, "aarch64-apple-darwin\n", ""),
            _ => healthy(program, args),
        }
    }
    fn no_node(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match program {
            "node" => Err(ToolError::NotFound {
                program: "node".into(),
            }),
            "rustup" => Err(ToolError::NotFound {
                program: "rustup".into(),
            }),
            _ => healthy(program, args),
        }
    }
    let root = sdk_workspace("toolchain-sdk")?;
    let report = check(&root, &[GuardrailName::Toolchain], &FakeRunner(sdk_healthy));
    assert!(report.passed(), "{}", report.render());

    let report = check(&root, &[GuardrailName::Toolchain], &FakeRunner(old_node));
    let text = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(
        text.contains("toolchain: node|node --version|") && text.contains("22.4.0"),
        "{text}"
    );
    assert!(text.contains("24"), "{text}");
    assert!(
        text.contains("rustup target add wasm32-unknown-unknown"),
        "{text}"
    );

    let report = check(&root, &[GuardrailName::Toolchain], &FakeRunner(no_node));
    let text = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(text.contains("https://nodejs.org"), "{text}");
    assert!(text.contains("rustup"), "{text}");
    Ok(())
}

#[test]
fn a_node_version_that_cannot_be_read_is_a_toolchain_failure() -> Result<(), String> {
    fn odd_node(program: &str, args: &[&str]) -> Result<ToolOutput, ToolError> {
        match (program, args) {
            ("node", _) => output(0, "node\n", ""),
            _ => sdk_healthy(program, args),
        }
    }
    let root = sdk_workspace("toolchain-odd-node")?;
    let report = check(&root, &[GuardrailName::Toolchain], &FakeRunner(odd_node));
    let text = messages(outcome_of(&report, GuardrailName::Toolchain));
    assert!(text.contains("could not read"), "{text}");
    Ok(())
}

/// The `tests` guardrail installs the AssemblyScript fixtures' packages before the tests, and
/// `audit` checks them, in the fixtures' folder.
struct Calls(std::sync::Mutex<Vec<String>>, bool);

impl ToolRunner for Calls {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        let folder = dir
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        locked(&self.0).push(format!("{folder}: {program} {}", args.join(" ")));
        match (self.1, program, args.first()) {
            (true, NPM, Some(&"ci")) => output(1, "", "npm error code E404"),
            (true, NPM, _) => Err(ToolError::NotFound {
                program: NPM.into(),
            }),
            _ => sdk_healthy(program, args),
        }
    }
}

#[test]
fn the_sdk_fixtures_are_installed_before_the_tests_and_audited() -> Result<(), String> {
    let root = sdk_workspace("tests-sdk")?;
    let runner = Calls(std::sync::Mutex::default(), false);
    let report = check(
        &root,
        &[GuardrailName::Tests, GuardrailName::Audit],
        &runner,
    );
    assert!(report.passed(), "{}", report.render());
    let calls = locked(&runner.0).clone();
    let install = format!("assemblyscript: {NPM} ci --no-audit --no-fund");
    let audit = format!("assemblyscript: {NPM} audit --audit-level=low");
    let position = |wanted: &str| calls.iter().position(|call| call == wanted);
    let tests = calls
        .iter()
        .position(|call| call.contains("nextest --workspace"));
    assert!(
        position(&install).is_some() && position(&install) < tests,
        "{calls:?}"
    );
    assert!(position(&audit).is_some(), "{calls:?}");
    let release = Calls(std::sync::Mutex::default(), false);
    assert!(check(&root, &[GuardrailName::Performance], &release).passed());
    assert_eq!(
        locked(&release.0).first(),
        Some(&install),
        "{:?}",
        locked(&release.0)
    );

    let failing = Calls(std::sync::Mutex::default(), true);
    let report = check(
        &root,
        &[GuardrailName::Tests, GuardrailName::Audit],
        &failing,
    );
    let tests = messages(outcome_of(&report, GuardrailName::Tests));
    assert!(
        tests.contains(&format!("{NPM} ci")) && tests.contains("E404"),
        "{tests}"
    );
    assert!(
        !locked(&failing.0)
            .iter()
            .any(|call| call.contains("nextest --workspace")),
        "tests ran without their fixtures"
    );
    let audit = messages(outcome_of(&report, GuardrailName::Audit));
    assert!(audit.contains(&format!("{NPM} audit")), "{audit}");
    Ok(())
}
