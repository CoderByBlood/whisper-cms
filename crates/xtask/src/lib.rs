//! WhisperCMS development tooling: the local guardrails behind `cargo xtask check`.
//!
//! `xtask` sits outside the architecture's circles: it depends on no workspace crate and nothing
//! may depend on it. Its public items are the contracts in
//! `specs/001-workspace-guardrails/contracts/xtask-lib.md`,
//! `specs/002-ci-pipeline/contracts/xtask-lib.md`,
//! `specs/017-performance-benchmarks/contracts/xtask-lib.md`, and
//! `specs/018-server-runtime/contracts/library-api.md`. Pure functions turn inputs (metadata,
//! sources, allowlist, tool output) into findings; external programs run through [`ToolRunner`].

mod accessibility;
mod allowlist;
mod benchmarks;
mod chromium;
mod commands;
mod coverage;
mod default_theme;
mod dependency_graph;
mod miri;
mod mobile;
mod mutants;
mod part;
mod reference;
mod report;
mod request_path;
mod required_checks;
mod runner;
mod scheduled;
mod settings;
mod source_rules;
mod tools;
mod workspace;

use std::path::Path;
use std::time::Instant;

use mobile::Phones;

pub use accessibility::accessibility_guardrail;
pub use allowlist::{Allowlist, DynEntry, UnsafeEntry, allowlist_findings, parse_allowlist};
pub use benchmarks::{
    Allowance, BenchmarkDescription, BenchmarksError, Bound, Comparison, Explanation, Measurement,
    Tolerance, Verdict, benchmarks_command, benchmarks_guardrail, compare, instructions,
    new_explanations, parse_descriptions, parse_explanations,
};
pub use chromium::{CHROMIUM_BUILD, Machine, chromium};
pub use coverage::{
    CoverageExport, CoverageRegion, MergedCoverage, Metric, coverage_export_command,
    coverage_merge_command, export_from_json, export_from_llvm_json, export_to_json,
    merge_coverage, merge_coverage_files, write_coverage_export,
};
pub use default_theme::{DEFAULT_THEME, DefaultTheme, default_theme_command};
pub use dependency_graph::{
    BANNED_CORE_CRATES, BannedList, Category, dependency_graph_findings, parse_banned_list,
    request_path_graph_findings,
};
pub use mutants::{Quarter, mutant_findings, mutants_command, mutated_files};
pub use part::Part;
pub use reference::{reference_command, reference_findings};
pub use report::{Finding, Findings, GuardrailName, GuardrailResult, Outcome, Report};
pub use request_path::{
    REQUEST_PATH, RequestPath, parse_request_path, request_path_source_findings,
    unmatched_request_path_names,
};
pub use required_checks::{
    REQUIRED_CHECKS_FILE, RequiredChecks, RulesetUpdate, apply_required_checks,
    parse_required_checks, required_checks_command, ruleset_checks, ruleset_with_checks,
    unreported_checks,
};
pub use runner::{ProcessRunner, ToolError, ToolOutput, ToolRunner};
pub use scheduled::{
    IssueAction, OpenIssue, ScheduledJob, describe_action, issue_action, run_scheduled,
    scheduled_command, sync_issue,
};
pub use settings::{XtaskSettings, parse_settings, toolchain_targets};
pub use source_rules::{
    assemblyscript_findings, endpoint_findings, service_findings, setting_findings,
    source_rule_findings,
};
pub use workspace::{ConfigFile, SourceFile};

/// Runs the selected guardrails against the workspace at `root` and returns every result, in the
/// contract's order, each guardrail once. Never stops at a failure. Reads files under `root`;
/// runs tools through `runner`.
pub fn check<R: ToolRunner>(root: &Path, selected: &[GuardrailName], runner: &R) -> Report {
    check_with(root, selected, None, runner, BANNED_CORE_CRATES, |_| ())
}

/// [`check`] with a banned core crate list given as text, calling `on_result` as each guardrail
/// finishes so the caller can print progress. With a `part`, the `tests` and `performance` guardrails run only
/// that part of their tests.
pub fn check_with<R: ToolRunner, F: FnMut(&GuardrailResult)>(
    root: &Path,
    selected: &[GuardrailName],
    part: Option<Part>,
    runner: &R,
    banned_list: &str,
    mut on_result: F,
) -> Report {
    let names: Vec<GuardrailName> = GuardrailName::ALL
        .into_iter()
        .filter(|name| selected.contains(name))
        .collect();
    let tests_ran = names.contains(&GuardrailName::Tests);
    Report::new(
        names
            .into_iter()
            .map(|name| {
                let started = Instant::now();
                let outcome = run(name, root, part, runner, banned_list, tests_ran);
                let result = GuardrailResult {
                    name,
                    outcome,
                    duration: started.elapsed(),
                };
                on_result(&result);
                result
            })
            .collect(),
    )
}

fn run<R: ToolRunner>(
    name: GuardrailName,
    root: &Path,
    part: Option<Part>,
    runner: &R,
    banned_list: &str,
    tests_ran: bool,
) -> Outcome {
    match name {
        GuardrailName::Toolchain => tools::toolchain(root, runner),
        GuardrailName::Fmt => tools::fmt(root, runner),
        GuardrailName::Clippy => tools::clippy(root, runner),
        GuardrailName::Tests => tools::tests(root, part, runner),
        GuardrailName::Doctests => tools::doctests(root, runner),
        GuardrailName::Coverage => tools::coverage(root, runner, tests_ran),
        GuardrailName::Performance => tools::performance(root, part, runner),
        GuardrailName::Benchmarks => benchmarks_guardrail(root, std::env::consts::OS, runner),
        GuardrailName::MobileAndroid => mobile::guardrail(root, Phones::Android, runner),
        GuardrailName::MobileIos => mobile::guardrail(root, Phones::Ios, runner),
        GuardrailName::DependencyGraph => dependency_graph::guardrail(root, runner, banned_list),
        GuardrailName::Allowlist => allowlist::guardrail(root),
        GuardrailName::SourceRules => source_rules::guardrail(root),
        GuardrailName::Deny => tools::deny(root, runner),
        GuardrailName::Audit => tools::audit(root, runner),
        GuardrailName::Miri => miri::guardrail(root, runner),
        GuardrailName::Accessibility => accessibility_guardrail(root, &Machine::this(), runner),
    }
}
