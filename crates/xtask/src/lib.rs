//! WhisperCMS development tooling: the local guardrails behind `cargo xtask check`.
//!
//! `xtask` sits outside the architecture's circles: it depends on no workspace crate and nothing
//! may depend on it. Its public items are the contracts in
//! `specs/001-workspace-guardrails/contracts/xtask-lib.md`. Pure functions turn inputs (metadata,
//! sources, allowlist, tool output) into findings; external programs run through [`ToolRunner`].

mod allowlist;
mod dependency_graph;
mod report;
mod runner;
mod source_rules;
mod tools;
mod workspace;

use std::path::Path;
use std::time::Instant;

pub use allowlist::{Allowlist, DynEntry, UnsafeEntry, allowlist_findings, parse_allowlist};
pub use dependency_graph::{
    BANNED_CORE_CRATES, BannedList, Category, dependency_graph_findings, parse_banned_list,
};
pub use report::{Finding, Findings, GuardrailName, GuardrailResult, Outcome, Report};
pub use runner::{ProcessRunner, ToolError, ToolOutput, ToolRunner};
pub use source_rules::source_rule_findings;
pub use workspace::{ConfigFile, SourceFile};

/// Runs the selected guardrails against the workspace at `root` and returns every result, in the
/// contract's order, each guardrail once. Never stops at a failure. Reads files under `root`;
/// runs tools through `runner`.
pub fn check<R: ToolRunner>(root: &Path, selected: &[GuardrailName], runner: &R) -> Report {
    check_with(root, selected, runner, BANNED_CORE_CRATES, |_| ())
}

/// [`check`] with a banned core crate list given as text, calling `on_result` as each guardrail
/// finishes so the caller can print progress.
pub fn check_with<R: ToolRunner, F: FnMut(&GuardrailResult)>(
    root: &Path,
    selected: &[GuardrailName],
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
                let outcome = run(name, root, runner, banned_list, tests_ran);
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
    runner: &R,
    banned_list: &str,
    tests_ran: bool,
) -> Outcome {
    match name {
        GuardrailName::Toolchain => tools::toolchain(root, runner),
        GuardrailName::Fmt => tools::fmt(root, runner),
        GuardrailName::Clippy => tools::clippy(root, runner),
        GuardrailName::Tests => tools::tests(root, runner),
        GuardrailName::Doctests => tools::doctests(root, runner),
        GuardrailName::Coverage => tools::coverage(root, runner, tests_ran),
        GuardrailName::DependencyGraph => dependency_graph::guardrail(root, runner, banned_list),
        GuardrailName::Allowlist => allowlist::guardrail(root),
        GuardrailName::SourceRules => source_rules::guardrail(root),
        GuardrailName::Deny => tools::deny(root, runner),
        GuardrailName::Audit => tools::audit(root, runner),
        GuardrailName::Miri => allowlist::miri(root),
    }
}
