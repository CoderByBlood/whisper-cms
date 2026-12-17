//! The `mobile` guardrail: the crates used by admin clients build for every mobile target pinned
//! in `rust-toolchain.toml` (Principle XVIII.5, research R5).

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

/// One build per target, or the outcome when nothing can be built.
fn plan(root: &Path) -> Result<Vec<Planned>, Outcome> {
    let settings = read_settings(root, SETTINGS_RULE).map_err(Outcome::failed)?;
    let targets = read_targets(root, SETTINGS_RULE).map_err(Outcome::failed)?;
    if targets.is_empty() {
        return Err(Outcome::NotApplicable(
            "rust-toolchain.toml lists no targets".to_owned(),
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
            let args = ["build", "--lib", "--locked", "--target", target]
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
