//! Workspace settings for `xtask`: `[workspace.metadata.xtask]` in the root `Cargo.toml` and the
//! `targets` of `rust-toolchain.toml` (specs/002-ci-pipeline/data-model.md).

use std::fs;
use std::path::Path;

use crate::report::Finding;

const ADMIN_CLIENT_CRATES: &str = "admin-client-crates";
const MIRI_TOOLCHAIN: &str = "miri-toolchain";

/// The settings in `[workspace.metadata.xtask]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XtaskSettings {
    /// The crates used by admin clients, built for every mobile target.
    pub admin_client_crates: Vec<String>,
    /// The nightly toolchain that runs Miri, such as `nightly-2026-12-14`.
    pub miri_toolchain: Option<String>,
}

/// Parses `[workspace.metadata.xtask]` from the root manifest's text. A missing table or key
/// takes its default: no crates, no toolchain.
///
/// # Errors
///
/// A message naming the key when the manifest is not TOML, `admin-client-crates` is not a list of
/// strings, or `miri-toolchain` is not a string.
pub fn parse_settings(manifest: &str) -> Result<XtaskSettings, String> {
    let table: toml::Table =
        toml::from_str(manifest).map_err(|error| format!("is not valid TOML: {error}"))?;
    let xtask = table
        .get("workspace")
        .and_then(|workspace| workspace.get("metadata"))
        .and_then(|metadata| metadata.get("xtask"));
    let admin_client_crates = xtask
        .and_then(|xtask| xtask.get(ADMIN_CLIENT_CRATES))
        .map(|value| {
            string_list(value).ok_or_else(|| {
                format!("`{ADMIN_CLIENT_CRATES}` in [workspace.metadata.xtask] must be a list of crate names")
            })
        })
        .transpose()?
        .unwrap_or_default();
    let miri_toolchain = xtask
        .and_then(|xtask| xtask.get(MIRI_TOOLCHAIN))
        .map(|value| {
            value.as_str().map(str::to_owned).ok_or_else(|| {
                format!("`{MIRI_TOOLCHAIN}` in [workspace.metadata.xtask] must be a string")
            })
        })
        .transpose()?;
    Ok(XtaskSettings {
        admin_client_crates,
        miri_toolchain,
    })
}

/// The `[toolchain] targets` of `rust-toolchain.toml` text; empty when absent.
///
/// # Errors
///
/// A message when the text is not TOML or `targets` is not a list of strings.
pub fn toolchain_targets(toolchain_file: &str) -> Result<Vec<String>, String> {
    let table: toml::Table =
        toml::from_str(toolchain_file).map_err(|error| format!("is not valid TOML: {error}"))?;
    table
        .get("toolchain")
        .and_then(|toolchain| toolchain.get("targets"))
        .map(|value| {
            string_list(value)
                .ok_or_else(|| "`[toolchain] targets` must be a list of target names".to_owned())
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

fn string_list(value: &toml::Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// Reads and parses the settings of the workspace at `root`; a finding under `rule` otherwise.
pub(crate) fn read_settings(root: &Path, rule: &str) -> Result<XtaskSettings, Finding> {
    read(root, "Cargo.toml", rule).and_then(|text| {
        parse_settings(&text).map_err(|message| Finding::new(rule, "Cargo.toml", message))
    })
}

/// Reads and parses the toolchain targets of the workspace at `root`.
pub(crate) fn read_targets(root: &Path, rule: &str) -> Result<Vec<String>, Finding> {
    read(root, "rust-toolchain.toml", rule).and_then(|text| {
        toolchain_targets(&text)
            .map_err(|message| Finding::new(rule, "rust-toolchain.toml", message))
    })
}

fn read(root: &Path, file: &str, rule: &str) -> Result<String, Finding> {
    fs::read_to_string(root.join(file))
        .map_err(|error| Finding::new(rule, file, format!("could not be read: {error}")))
}

/// Deliberately untested: proves CI fails on uncovered code (feature 02, SC-004). Never merge.
#[must_use]
pub fn untested_for_ci_check() -> u32 {
    42
}
