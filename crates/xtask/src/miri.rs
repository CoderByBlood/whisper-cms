//! The `miri` guardrail: every crate with an `[[unsafe]]` allowlist entry passes its tests under
//! Miri on the pinned nightly (Principle XIV.5, research R6). A crate of which each entry says why Miri
//! cannot check it is left out, and said to be.

use std::collections::BTreeSet;
use std::path::Path;

use crate::allowlist::{UnsafeEntry, read_allowlist};
use crate::commands::{Planned, Ran, failure, outcome_of_runs, run_all};
use crate::report::{Finding, Outcome};
use crate::runner::ToolRunner;
use crate::settings::read_settings;

const RULE: &str = "miri: undefined behavior";
const SETTINGS_RULE: &str = "miri: settings";
const TOOL_RULE: &str = "miri: required tool";

/// The `miri` guardrail.
pub(crate) fn guardrail<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    match plan(root) {
        Ok(plan) => outcome(
            &plan.toolchain,
            run_all(plan.commands, root, runner),
            plan.left_out,
        ),
        Err(outcome) => outcome,
    }
}

/// What the guardrail does.
struct Plan {
    toolchain: String,
    /// The version check first, then one test run per crate.
    commands: Vec<Planned>,
    /// A line for each module of a crate that is left out.
    left_out: Vec<String>,
}

/// The lines for the modules of `entries` that Miri cannot check, whose crates are not in `checked`.
fn left_out(entries: &[UnsafeEntry], checked: &BTreeSet<&str>) -> Vec<String> {
    { entries.iter() }
        .filter(|entry| !checked.contains(entry.crate_name.as_str()))
        .filter_map(|entry| {
            let reason = entry.no_miri.as_ref();
            reason.map(|reason| {
                format!(
                    "not checked: `{}` of `{}`: {reason}",
                    entry.module, entry.crate_name
                )
            })
        })
        .collect()
}

fn plan(root: &Path) -> Result<Plan, Outcome> {
    let allowlist = read_allowlist(root).map_err(Outcome::from_findings)?;
    let entries = allowlist.unsafe_entries;
    let checked: BTreeSet<&str> = { entries.iter() }
        .filter(|entry| entry.no_miri.is_none())
        .map(|entry| entry.crate_name.as_str())
        .collect();
    let left_out = left_out(&entries, &checked);
    if checked.is_empty() {
        let none = "no [[unsafe]] entries that Miri can check in allowlist.toml".to_owned();
        let all: Vec<String> = std::iter::once(none).chain(left_out).collect();
        return Err(Outcome::NotApplicable(all.join("; ")));
    }
    let crates: BTreeSet<String> = { checked.into_iter() }
        .map(|name| package_name(root, name.to_owned()))
        .collect();
    let toolchain = read_settings(root, SETTINGS_RULE)
        .map_err(Outcome::failed)?
        .miri_toolchain
        .filter(|name| is_dated_nightly(name))
        .ok_or_else(|| {
            Outcome::failed(Finding::new(
                SETTINGS_RULE,
                "Cargo.toml",
                "`miri-toolchain` in [workspace.metadata.xtask] must name a dated nightly such as \
                 \"nightly-2026-12-14\" when allowlist.toml has [[unsafe]] entries",
            ))
        })?;
    let plus = format!("+{toolchain}");
    let version = Planned::new(
        "cargo",
        vec![plus.clone(), "miri".into(), "--version".into()],
        "miri",
    );
    let tests = crates.into_iter().map(|name| {
        Planned::new(
            "cargo",
            vec![
                plus.clone(),
                "miri".into(),
                "test".into(),
                "--locked".into(),
                "-p".into(),
                name.clone(),
            ],
            name,
        )
    });
    Ok(Plan {
        toolchain,
        commands: std::iter::once(version).chain(tests).collect(),
        left_out,
    })
}

fn outcome(toolchain: &str, ran: Vec<Ran>, left_out: Vec<String>) -> Outcome {
    let mut ran = ran.into_iter();
    let version_failed = ran.next().and_then(|(_, result)| failure(&result));
    match version_failed {
        Some(output) => Outcome::failed(Finding::new(
            TOOL_RULE,
            format!("cargo +{toolchain} miri --version"),
            format!(
                "Miri is not installed for {toolchain}; install it with \
                 `rustup toolchain install {toolchain} --component miri`\n{output}"
            ),
        )),
        None => match outcome_of_runs(RULE, &ran.collect::<Vec<_>>()) {
            Outcome::Passed if !left_out.is_empty() => Outcome::PassedWith(left_out),
            outcome => outcome,
        },
    }
}

/// `nightly-YYYY-MM-DD`.
/// The package name of the crate in `crates/<folder>`, which `cargo -p` needs; the allowlist names
/// the folder. A folder without a readable `Cargo.toml` package name is taken as the package name.
fn package_name(root: &Path, folder: String) -> String {
    #[derive(serde::Deserialize)]
    struct Manifest {
        package: Package,
    }
    #[derive(serde::Deserialize)]
    struct Package {
        name: String,
    }
    std::fs::read_to_string(root.join("crates").join(&folder).join("Cargo.toml"))
        .ok()
        .and_then(|text| toml::from_str::<Manifest>(&text).ok())
        .map_or(folder, |manifest| manifest.package.name)
}

fn is_dated_nightly(name: &str) -> bool {
    name.strip_prefix("nightly-").is_some_and(|date| {
        date.len() == 10
            && date.char_indices().all(|(index, c)| {
                if index == 4 || index == 7 {
                    c == '-'
                } else {
                    c.is_ascii_digit()
                }
            })
    })
}
