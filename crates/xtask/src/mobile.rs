//! The `mobile` guardrail: the crates used by admin clients build for every mobile target pinned
//! in `rust-toolchain.toml` (Principle XVIII.5, research R5). Other pinned targets, such as the
//! WebAssembly target of plugins (specs/024-extension-sdk/research.md R2), are not built here.

use std::path::Path;

use crate::commands::{Planned, outcome_of_runs, run_all};
use crate::report::{Finding, Outcome};
use crate::runner::ToolRunner;
use crate::settings::{read_settings, read_targets};

const RULE: &str = "mobile: build";
const SETTINGS_RULE: &str = "mobile: settings";

/// The `mobile` guardrail.
pub(crate) fn guardrail<R: ToolRunner>(root: &Path, runner: &R) -> Outcome {
    match plan(root) {
        Ok(builds) => outcome_of_runs(RULE, &run_all(builds, root, runner)),
        Err(outcome) => outcome,
    }
}

/// Leaves out the optimization that test builds give libraries: nothing runs what is built here, and it
/// would be done again for each target.
const PLAIN: &str = r#"profile.dev.package."*".opt-level=0"#;

/// Whether a target triple is an Android or iOS platform; iPadOS uses the iOS targets.
fn is_mobile(target: &str) -> bool {
    target
        .split('-')
        .any(|part| part.starts_with("android") || part == "ios")
}

/// One build per target, or the outcome when nothing can be built.
fn plan(root: &Path) -> Result<Vec<Planned>, Outcome> {
    let settings = read_settings(root, SETTINGS_RULE).map_err(Outcome::failed)?;
    let targets: Vec<String> = read_targets(root, SETTINGS_RULE)
        .map_err(Outcome::failed)?
        .into_iter()
        .filter(|target| is_mobile(target))
        .collect();
    if targets.is_empty() {
        return Err(Outcome::NotApplicable(
            "rust-toolchain.toml lists no mobile targets (Android or iOS)".to_owned(),
        ));
    }
    if settings.admin_client_crates.is_empty() {
        return Err(Outcome::failed(Finding::new(
            SETTINGS_RULE,
            "Cargo.toml",
            "`admin-client-crates` in [workspace.metadata.xtask] must name at least one crate \
             (Principle XVIII.5)",
        )));
    }
    Ok(targets
        .iter()
        .map(|target| {
            let args = [
                "build", "--lib", "--locked", "--config", PLAIN, "--target", target,
            ]
            .into_iter()
            .map(str::to_owned)
            .chain(
                settings
                    .admin_client_crates
                    .iter()
                    .flat_map(|name| ["-p".to_owned(), name.clone()]),
            )
            .collect();
            Planned::new("cargo", args, target.clone())
        })
        .collect())
}
