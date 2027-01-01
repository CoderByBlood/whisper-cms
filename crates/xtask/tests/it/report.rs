//! Contract tests for guardrail results and the rendered report (contracts/xtask-lib.md,
//! contracts/xtask-cli.md).

use std::time::Duration;

use xtask::{Finding, Findings, GuardrailName, GuardrailResult, Outcome, Report};

fn result(name: GuardrailName, outcome: Outcome) -> GuardrailResult {
    GuardrailResult {
        name,
        outcome,
        duration: Duration::from_millis(1500),
    }
}

#[test]
fn no_findings_is_a_pass() {
    assert_eq!(Outcome::from_findings(Vec::new()), Outcome::Passed);
}

#[test]
fn findings_are_a_failure_that_keeps_every_finding_in_order() {
    let first = Finding::new("rule-a", "loc-a", "message a");
    let second = Finding::new("rule-b", "loc-b", "message b");
    let outcome = Outcome::from_findings(vec![first.clone(), second.clone()]);
    let Outcome::Failed(findings) = outcome else {
        panic!("expected a failure, got {outcome:?}");
    };
    assert_eq!(findings.count(), 2);
    assert_eq!(findings.iter().collect::<Vec<_>>(), vec![&first, &second]);
}

#[test]
fn a_single_failure_holds_one_finding() {
    let finding = Finding::new("rule", "loc", "message");
    assert_eq!(
        Outcome::failed(finding.clone()),
        Outcome::from_findings(vec![finding])
    );
}

#[test]
fn findings_cannot_be_empty() {
    assert_eq!(Findings::new(Vec::new()), None);
}

#[test]
fn every_guardrail_has_its_command_line_name_in_run_order() {
    let names: Vec<&str> = GuardrailName::ALL.iter().map(|n| n.as_str()).collect();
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
        ]
    );
    assert_eq!(
        GuardrailName::DependencyGraph.to_string(),
        "dependency-graph"
    );
}

#[test]
fn a_report_passes_when_nothing_failed() {
    let report = Report::new(vec![
        result(GuardrailName::Toolchain, Outcome::Passed),
        result(GuardrailName::Miri, Outcome::NotApplicable("reason".into())),
    ]);
    assert!(report.passed());
    assert_eq!(report.results().len(), 2);
}

#[test]
fn a_pass_with_notes_is_a_pass_that_renders_them() {
    let passed = Outcome::PassedWith(vec!["note one".into(), "note two".into()]);
    let report = Report::new(vec![result(GuardrailName::Tests, passed)]);
    assert!(report.passed());
    assert_eq!(
        report.render(),
        "PASS  tests             1.5s\n\
         \x20     note one\n\
         \x20     note two\n\
         1 passed, 0 failed, 0 not applicable\n"
    );
}

#[test]
fn a_report_fails_when_any_guardrail_failed() {
    let report = Report::new(vec![
        result(GuardrailName::Toolchain, Outcome::Passed),
        result(
            GuardrailName::Fmt,
            Outcome::failed(Finding::new("fmt", "src/lib.rs", "not formatted")),
        ),
    ]);
    assert!(!report.passed());
}

#[test]
fn the_report_renders_every_guardrail_its_findings_and_a_summary() {
    let report = Report::new(vec![
        result(GuardrailName::Toolchain, Outcome::Passed),
        result(
            GuardrailName::DependencyGraph,
            Outcome::from_findings(vec![
                Finding::new("rule-a", "loc-a", "line one\nline two"),
                Finding::new("rule-b", "loc-b", "message"),
            ]),
        ),
        result(
            GuardrailName::Miri,
            Outcome::NotApplicable("no [[unsafe]] entries".into()),
        ),
    ]);
    assert_eq!(
        report.render(),
        "PASS  toolchain         1.5s\n\
         FAIL  dependency-graph  1.5s\n\
         \x20     rule-a: loc-a\n\
         \x20       line one\n\
         \x20       line two\n\
         \x20     rule-b: loc-b\n\
         \x20       message\n\
         N/A   miri              1.5s  no [[unsafe]] entries\n\
         1 passed, 1 failed, 1 not applicable\n"
    );
}
