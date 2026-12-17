//! The required checks on `main`, kept in `.github/required-checks.toml` and applied to the
//! repository's ruleset by a maintainer (research R8, data-model.md "Required-check list").

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::runner::{ToolError, ToolOutput, ToolRunner};
use crate::tools::failure_message;

/// The file that lists the required checks, relative to the workspace root.
pub const REQUIRED_CHECKS_FILE: &str = ".github/required-checks.toml";

const RULE_TYPE: &str = "required_status_checks";
/// Fields of a ruleset that its update request accepts.
const WRITABLE: [&str; 5] = [
    "name",
    "target",
    "enforcement",
    "conditions",
    "bypass_actors",
];

/// The parsed `.github/required-checks.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct RequiredChecks {
    /// `owner/name` of the repository.
    pub repository: String,
    /// The name of the ruleset that protects `main`.
    pub ruleset: String,
    /// The app that must report each check (GitHub Actions is 15368).
    pub integration_id: u64,
    /// The check names `main` requires.
    pub checks: Vec<String>,
}

/// Parses `.github/required-checks.toml`.
///
/// # Errors
///
/// A message when a key is missing or malformed, `checks` is empty, or a check is listed twice.
pub fn parse_required_checks(text: &str) -> Result<RequiredChecks, String> {
    let required: RequiredChecks = toml::from_str(text).map_err(|error| error.to_string())?;
    let unique: BTreeSet<&String> = required.checks.iter().collect();
    if required.checks.is_empty() {
        Err("`checks` must list at least one check".to_owned())
    } else if unique.len() == required.checks.len() {
        Ok(required)
    } else {
        Err("`checks` lists a check more than once".to_owned())
    }
}

/// The ruleset JSON, as the API returns it, turned into an update request: only the writable
/// fields, with its `required_status_checks` rule replaced, or added, to require exactly the
/// listed checks from the listed app. Every other rule, condition, and bypass actor is kept.
///
/// # Errors
///
/// A message when `ruleset_json` is not a ruleset.
pub fn ruleset_with_checks(
    ruleset_json: &str,
    required: &RequiredChecks,
) -> Result<String, String> {
    let ruleset: Value = serde_json::from_str(ruleset_json)
        .map_err(|error| format!("the ruleset is not JSON: {error}"))?;
    let rules = ruleset
        .get("rules")
        .and_then(Value::as_array)
        .ok_or("the ruleset has no `rules` list")?;
    let checks: Vec<Value> = required
        .checks
        .iter()
        .map(|context| json!({ "context": context, "integration_id": required.integration_id }))
        .collect();
    let rule = json!({
        "type": RULE_TYPE,
        "parameters": {
            "strict_required_status_checks_policy": false,
            "do_not_enforce_on_create": false,
            "required_status_checks": checks,
        }
    });
    let rules: Vec<Value> = rules
        .iter()
        .filter(|rule| rule.get("type").and_then(Value::as_str) != Some(RULE_TYPE))
        .cloned()
        .chain([rule])
        .collect();
    let mut update: serde_json::Map<String, Value> = WRITABLE
        .iter()
        .filter_map(|key| {
            ruleset
                .get(*key)
                .map(|value| ((*key).to_owned(), value.clone()))
        })
        .collect();
    update.insert("rules".to_owned(), Value::Array(rules));
    Ok(serde_json::to_string_pretty(&Value::Object(update)).unwrap_or_default())
}

/// The check names in a ruleset's `required_status_checks` rule, empty when it has none.
///
/// # Errors
///
/// A message when `ruleset_json` is not JSON.
pub fn ruleset_checks(ruleset_json: &str) -> Result<Vec<String>, String> {
    let ruleset: Value = serde_json::from_str(ruleset_json)
        .map_err(|error| format!("the ruleset is not JSON: {error}"))?;
    Ok(ruleset
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|rule| rule.get("type").and_then(Value::as_str) == Some(RULE_TYPE))
        .filter_map(|rule| rule.pointer("/parameters/required_status_checks"))
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|check| check.get("context").and_then(Value::as_str))
        .map(str::to_owned)
        .collect())
}

/// The required checks that never reported among `check_runs_json`, the API's check-runs
/// response for a commit.
///
/// # Errors
///
/// A message when `check_runs_json` is not a check-runs response.
pub fn unreported_checks(
    required: &RequiredChecks,
    check_runs_json: &str,
) -> Result<Vec<String>, String> {
    let runs: Value = serde_json::from_str(check_runs_json)
        .map_err(|error| format!("the check runs are not JSON: {error}"))?;
    let reported: BTreeSet<&str> = runs
        .get("check_runs")
        .and_then(Value::as_array)
        .ok_or("the check-runs response has no `check_runs` list")?
        .iter()
        .filter_map(|run| run.get("name").and_then(Value::as_str))
        .collect();
    Ok(required
        .checks
        .iter()
        .filter(|name| !reported.contains(name.as_str()))
        .cloned()
        .collect())
}

/// The ruleset `apply_required_checks` wrote, or would write, and the checks that never reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesetUpdate {
    /// The ruleset's id.
    pub id: u64,
    /// The update request body.
    pub ruleset: String,
    /// The ruleset's required checks before the update.
    pub current: Vec<String>,
    /// Required checks with no check run on the latest commit of the default branch.
    pub unreported: Vec<String>,
}

/// Reads the named ruleset with `gh`, writes the update unless `dry_run`, and lists the checks
/// that have never reported on the default branch.
///
/// # Errors
///
/// A message when `gh` fails (for example, without administrator rights), the ruleset is not
/// found, or a response cannot be read.
pub fn apply_required_checks<R: ToolRunner>(
    required: &RequiredChecks,
    root: &Path,
    runner: &R,
    dry_run: bool,
) -> Result<RulesetUpdate, String> {
    let gh = |args: &[&str]| gh_output(args, runner.run("gh", args, root));
    let repository = &required.repository;
    let id = ruleset_id(
        &gh(&["api", &format!("repos/{repository}/rulesets")])?,
        &required.ruleset,
    )?;
    let path = format!("repos/{repository}/rulesets/{id}");
    let current_json = gh(&["api", &path])?;
    let current = ruleset_checks(&current_json)?;
    let ruleset = ruleset_with_checks(&current_json, required)?;
    if !dry_run {
        let file = write_request(root, &ruleset)?;
        gh(&["api", "--method", "PUT", &path, "--input", &file])?;
    }
    let runs = gh(&[
        "api",
        &format!("repos/{repository}/commits/HEAD/check-runs?per_page=100"),
    ])?;
    Ok(RulesetUpdate {
        id,
        ruleset,
        current,
        unreported: unreported_checks(required, &runs)?,
    })
}

fn gh_output(args: &[&str], result: Result<ToolOutput, ToolError>) -> Result<String, String> {
    let output = result.map_err(|error| error.to_string())?;
    if output.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "`gh {}` failed (applying needs administrator rights on the repository):\n{}",
            args.join(" "),
            failure_message(&output)
        ))
    }
}

fn ruleset_id(list_json: &str, name: &str) -> Result<u64, String> {
    let list: Value = serde_json::from_str(list_json)
        .map_err(|error| format!("the ruleset list is not JSON: {error}"))?;
    list.as_array()
        .into_iter()
        .flatten()
        .find(|ruleset| ruleset.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|ruleset| ruleset.get("id"))
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("the repository has no ruleset named `{name}`"))
}

/// Writes the request body under `target/xtask/` and returns its path.
fn write_request(root: &Path, ruleset: &str) -> Result<String, String> {
    let dir = root.join("target").join("xtask");
    let file = dir.join("ruleset.json");
    fs::create_dir_all(&dir)
        .and_then(|()| fs::write(&file, ruleset))
        .map_err(|error| format!("{} could not be written: {error}", file.display()))?;
    Ok(file.to_string_lossy().into_owned())
}

/// `cargo xtask required-checks apply|show`: reads `file` (relative to `root`), then applies the
/// checks (`apply`, unless `dry_run`) or compares them with the ruleset (`show`).
///
/// # Errors
///
/// A message when the file is invalid, `gh` fails, or the ruleset is not found.
pub fn required_checks_command<R: ToolRunner>(
    root: &Path,
    file: &Path,
    apply: bool,
    dry_run: bool,
    runner: &R,
) -> Result<String, String> {
    let path = root.join(file);
    let required = fs::read_to_string(&path)
        .map_err(|error| format!("could not be read: {error}"))
        .and_then(|text| parse_required_checks(&text))
        .map_err(|message| format!("{} {message}", path.display()))?;
    let update = apply_required_checks(&required, root, runner, dry_run || !apply)?;
    Ok(describe_update(&required, &update, apply, dry_run))
}

fn describe_update(
    required: &RequiredChecks,
    update: &RulesetUpdate,
    apply: bool,
    dry_run: bool,
) -> String {
    let wanted: BTreeSet<&String> = required.checks.iter().collect();
    let current: BTreeSet<&String> = update.current.iter().collect();
    let list = |names: Vec<&&String>| {
        names
            .iter()
            .map(|name| format!("  {name}\n"))
            .collect::<Vec<_>>()
            .concat()
    };
    let missing = list(wanted.difference(&current).collect());
    let extra = list(current.difference(&wanted).collect());
    let unreported = update
        .unreported
        .iter()
        .map(|name| format!("warning: `{name}` has never reported on the default branch\n"))
        .collect::<Vec<_>>()
        .concat();
    let header = match (apply, dry_run) {
        (true, true) => format!("would write ruleset {}:\n{}\n", update.id, update.ruleset),
        (true, false) => format!(
            "ruleset `{}` ({}) now requires {} checks\n",
            required.ruleset,
            update.id,
            required.checks.len()
        ),
        (false, _) => format!(
            "ruleset `{}` ({}) requires:\n{}listed in the file but not required:\n{}required but \
             not listed in the file:\n{}",
            required.ruleset,
            update.id,
            list(current.iter().collect()),
            missing,
            extra
        ),
    };
    header + &unreported
}
