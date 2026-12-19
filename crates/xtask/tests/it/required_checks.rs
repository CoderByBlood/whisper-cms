//! Contract tests for the required checks (contracts/xtask-lib.md "Required checks",
//! data-model.md "Required-check list").

use crate::temp;

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use serde_json::Value;
use xtask::{
    REQUIRED_CHECKS_FILE, RequiredChecks, ToolError, ToolOutput, ToolRunner, apply_required_checks,
    parse_required_checks, required_checks_command, ruleset_checks, ruleset_with_checks,
    unreported_checks,
};

use temp::temp_workspace;

const FILE: &str = "repository = \"o/r\"\nruleset = \"protect main\"\nintegration-id = 15368\n\
                    checks = [\"check (linux)\", \"coverage\"]\n";

/// The repository's ruleset as the API returned it on 2026-12-16 (no required checks).
const RULESET: &str = r#"{"id":6402346,"name":"protect main","target":"branch","source_type":"Repository","source":"o/r","enforcement":"active","conditions":{"ref_name":{"exclude":[],"include":["~DEFAULT_BRANCH"]}},"rules":[{"type":"deletion"},{"type":"non_fast_forward"},{"type":"pull_request","parameters":{"required_approving_review_count":1,"allowed_merge_methods":["squash","rebase"]}},{"type":"required_linear_history"}],"node_id":"RRS_x","created_at":"2025-06-30T16:37:40.361-04:00","updated_at":"2026-12-16T17:36:41.090-05:00","bypass_actors":[{"actor_id":null,"actor_type":"OrganizationAdmin","bypass_mode":"always"},{"actor_id":5,"actor_type":"RepositoryRole","bypass_mode":"always"}],"current_user_can_bypass":"always","_links":{"self":{"href":"x"}}}"#;

const RULESET_WITH_CHECKS: &str = r#"{"id":6402346,"name":"protect main","rules":[{"type":"deletion"},{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"old","integration_id":1},{"context":"coverage"}]}}]}"#;

const LIST: &str = r#"[{"id":1,"name":"other"},{"id":6402346,"name":"protect main"}]"#;
const RUNS: &str =
    r#"{"total_count":2,"check_runs":[{"name":"check (linux)"},{"name":"Analyze (python)"}]}"#;

fn required() -> Result<RequiredChecks, String> {
    parse_required_checks(FILE)
}

#[test]
fn the_file_is_parsed_and_invalid_files_are_rejected() -> Result<(), String> {
    assert_eq!(
        required()?,
        RequiredChecks {
            repository: "o/r".into(),
            ruleset: "protect main".into(),
            integration_id: 15368,
            checks: vec!["check (linux)".into(), "coverage".into()],
        }
    );
    for (text, expected) in [
        (
            FILE.replace("checks = [\"check (linux)\", \"coverage\"]", "checks = []"),
            "at least one",
        ),
        (
            FILE.replace("\"coverage\"]", "\"coverage\", \"coverage\"]"),
            "more than once",
        ),
        (FILE.replace("ruleset = \"protect main\"\n", ""), "ruleset"),
        (
            FILE.replace("integration-id = 15368", "integration-id = \"x\""),
            "integration",
        ),
    ] {
        let error = parse_required_checks(&text).err().unwrap_or_default();
        assert!(error.contains(expected), "{text}: {error}");
    }
    Ok(())
}

#[test]
fn the_repository_file_is_valid() -> Result<(), String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(REQUIRED_CHECKS_FILE);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let checks = parse_required_checks(&text)?.checks;
    assert_eq!(
        checks,
        vec![
            "check (linux)",
            "check (macos)",
            "check (windows)",
            "timing (linux)",
            "timing (macos)",
            "timing (windows)",
            "coverage"
        ]
    );
    Ok(())
}

fn parse(json: &str) -> Result<Value, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

#[test]
fn the_update_adds_the_rule_and_keeps_every_other_rule_and_writable_field() -> Result<(), String> {
    let update = parse(&ruleset_with_checks(RULESET, &required()?)?)?;
    let original = parse(RULESET)?;
    for key in [
        "name",
        "target",
        "enforcement",
        "conditions",
        "bypass_actors",
    ] {
        assert_eq!(update.get(key), original.get(key), "{key}");
    }
    for key in [
        "id",
        "node_id",
        "source",
        "source_type",
        "created_at",
        "updated_at",
        "_links",
        "current_user_can_bypass",
    ] {
        assert_eq!(update.get(key), None, "{key}");
    }
    let rules = update
        .get("rules")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let types: Vec<&str> = rules
        .iter()
        .filter_map(|r| r.get("type").and_then(Value::as_str))
        .collect();
    assert_eq!(
        types,
        vec![
            "deletion",
            "non_fast_forward",
            "pull_request",
            "required_linear_history",
            "required_status_checks"
        ]
    );
    assert_eq!(rules[2], original["rules"][2]);
    assert_eq!(
        rules[4]["parameters"]["required_status_checks"],
        serde_json::json!([
            {"context": "check (linux)", "integration_id": 15368},
            {"context": "coverage", "integration_id": 15368}
        ])
    );
    assert_eq!(
        rules[4]["parameters"]["strict_required_status_checks_policy"],
        Value::Bool(false)
    );
    Ok(())
}

#[test]
fn an_existing_rule_is_replaced_not_duplicated() -> Result<(), String> {
    let update = parse(&ruleset_with_checks(RULESET_WITH_CHECKS, &required()?)?)?;
    let rules = update["rules"].as_array().cloned().unwrap_or_default();
    assert_eq!(rules.len(), 2);
    assert_eq!(
        ruleset_checks(&update.to_string())?,
        vec!["check (linux)", "coverage"]
    );
    Ok(())
}

#[test]
fn input_that_is_not_a_ruleset_is_rejected() -> Result<(), String> {
    let required = required()?;
    assert!(ruleset_with_checks("{", &required).is_err());
    assert!(ruleset_with_checks("{\"name\":\"x\"}", &required).is_err_and(|e| e.contains("rules")));
    assert!(ruleset_checks("{").is_err());
    Ok(())
}

#[test]
fn current_checks_are_read_from_the_ruleset() -> Result<(), String> {
    assert_eq!(ruleset_checks(RULESET)?, Vec::<String>::new());
    assert_eq!(
        ruleset_checks(RULESET_WITH_CHECKS)?,
        vec!["old", "coverage"]
    );
    Ok(())
}

#[test]
fn unreported_checks_are_the_required_names_with_no_check_run() -> Result<(), String> {
    assert_eq!(unreported_checks(&required()?, RUNS)?, vec!["coverage"]);
    assert!(unreported_checks(&required()?, "{").is_err());
    assert!(unreported_checks(&required()?, "{}").is_err_and(|e| e.contains("check_runs")));
    Ok(())
}

type Answer = fn(&[&str]) -> Result<ToolOutput, ToolError>;

/// Answers `gh` with a function of its arguments and records each call.
struct Gh {
    answer: Answer,
    calls: RefCell<Vec<String>>,
}

impl Gh {
    fn new(answer: Answer) -> Self {
        Self {
            answer,
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl ToolRunner for Gh {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        assert_eq!(program, "gh");
        self.calls.borrow_mut().push(args.join(" "));
        (self.answer)(args)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "fake runners return this directly"
)]
fn out(status: i32, stdout: &str) -> Result<ToolOutput, ToolError> {
    Ok(ToolOutput {
        status,
        stdout: stdout.into(),
        stderr: if status == 0 {
            String::new()
        } else {
            "HTTP 403".into()
        },
    })
}

fn github(args: &[&str]) -> Result<ToolOutput, ToolError> {
    match args {
        ["api", "repos/o/r/rulesets"] => out(0, LIST),
        ["api", "repos/o/r/rulesets/6402346"] => out(0, RULESET),
        ["api", "--method", "PUT", ..] => out(0, "{}"),
        ["api", runs] if runs.contains("check-runs") => out(0, RUNS),
        _ => out(1, ""),
    }
}

fn workspace(name: &str) -> Result<PathBuf, String> {
    temp_workspace(name, &[(REQUIRED_CHECKS_FILE, FILE.as_bytes())])
}

#[test]
fn applying_writes_the_ruleset_and_reports_unreported_checks() -> Result<(), String> {
    let root = workspace("required-apply")?;
    let gh = Gh::new(github);
    let update = apply_required_checks(&required()?, &root, &gh, false)?;
    assert_eq!(update.id, 6_402_346);
    assert_eq!(update.unreported, vec!["coverage"]);
    assert_eq!(update.current, Vec::<String>::new());
    let calls = gh.calls.borrow().clone();
    assert_eq!(calls[0], "api repos/o/r/rulesets");
    assert_eq!(calls[1], "api repos/o/r/rulesets/6402346");
    assert!(
        calls[2].starts_with("api --method PUT repos/o/r/rulesets/6402346 --input "),
        "{}",
        calls[2]
    );
    assert_eq!(
        calls[3],
        "api repos/o/r/commits/HEAD/check-runs?per_page=100"
    );
    let written = std::fs::read_to_string(root.join("target/xtask/ruleset.json"))
        .map_err(|e| e.to_string())?;
    assert_eq!(written, update.ruleset);
    Ok(())
}

#[test]
fn a_dry_run_writes_nothing() -> Result<(), String> {
    let root = workspace("required-dry")?;
    let gh = Gh::new(github);
    apply_required_checks(&required()?, &root, &gh, true)?;
    assert!(gh.calls.borrow().iter().all(|call| !call.contains("PUT")));
    assert!(!root.join("target").exists());
    Ok(())
}

#[test]
fn failures_are_errors() -> Result<(), String> {
    let root = workspace("required-fail")?;
    let required = required()?;
    let cases: [(Answer, &str); 9] = [
        (
            |args| {
                if args == ["api", "repos/o/r/rulesets/6402346"] {
                    out(1, "")
                } else {
                    github(args)
                }
            },
            "rulesets/6402346",
        ),
        (
            |args| {
                if args == ["api", "repos/o/r/rulesets/6402346"] {
                    out(0, "{}")
                } else {
                    github(args)
                }
            },
            "rules",
        ),
        (
            |args| {
                if args[1].contains("check-runs") {
                    out(1, "")
                } else {
                    github(args)
                }
            },
            "check-runs",
        ),
        (
            |_| {
                Err(ToolError::NotFound {
                    program: "gh".into(),
                })
            },
            "not found",
        ),
        (|_| out(1, ""), "administrator rights"),
        (|_| out(0, "{"), "ruleset list"),
        (
            |args| {
                if args == ["api", "repos/o/r/rulesets"] {
                    out(0, "[]")
                } else {
                    github(args)
                }
            },
            "no ruleset named `protect main`",
        ),
        (
            |args| {
                if args.len() > 2 && args[1] == "--method" {
                    out(1, "")
                } else {
                    github(args)
                }
            },
            "PUT",
        ),
        (
            |args| {
                if args[1].contains("check-runs") {
                    out(0, "{}")
                } else {
                    github(args)
                }
            },
            "check_runs",
        ),
    ];
    for (answer, expected) in cases {
        let error = apply_required_checks(&required, &root, &Gh::new(answer), false)
            .err()
            .unwrap_or_default();
        assert!(error.contains(expected), "{expected}: {error}");
    }
    let blocked = temp_workspace(
        "required-blocked",
        &[("target", b"a file, not a directory")],
    )?;
    let error = apply_required_checks(&required, &blocked, &Gh::new(github), false)
        .err()
        .unwrap_or_default();
    assert!(error.contains("could not be written"), "{error}");
    let current = |args: &[&str]| {
        if args == ["api", "repos/o/r/rulesets/6402346"] {
            out(0, "{\"rules\":[]}x")
        } else {
            github(args)
        }
    };
    assert!(apply_required_checks(&required, &root, &Gh::new(current), true).is_err());
    Ok(())
}

#[test]
fn the_command_shows_applies_and_dry_runs() -> Result<(), String> {
    let root = workspace("required-command")?;
    let file = Path::new(REQUIRED_CHECKS_FILE);
    let shown = required_checks_command(&root, file, false, false, &Gh::new(github))?;
    assert!(
        shown.contains("listed in the file but not required:\n  check (linux)\n  coverage\n"),
        "{shown}"
    );
    assert!(
        shown.contains("warning: `coverage` has never reported"),
        "{shown}"
    );
    let gh = Gh::new(github);
    let dry = required_checks_command(&root, file, true, true, &gh)?;
    assert!(dry.starts_with("would write ruleset 6402346:\n{"), "{dry}");
    assert!(gh.calls.borrow().iter().all(|call| !call.contains("PUT")));
    let applied = required_checks_command(&root, file, true, false, &Gh::new(github))?;
    assert!(applied.contains("now requires 2 checks"), "{applied}");
    let with_checks = |args: &[&str]| {
        if args == ["api", "repos/o/r/rulesets/6402346"] {
            out(0, RULESET_WITH_CHECKS)
        } else {
            github(args)
        }
    };
    let shown = required_checks_command(&root, file, false, false, &Gh::new(with_checks))?;
    assert!(
        shown.contains("required but not listed in the file:\n  old\n"),
        "{shown}"
    );
    let missing = required_checks_command(
        &root,
        Path::new("nope.toml"),
        false,
        false,
        &Gh::new(github),
    );
    assert!(missing.is_err_and(|e| e.contains("nope.toml") && e.contains("could not be read")));
    let invalid = temp_workspace(
        "required-invalid",
        &[(REQUIRED_CHECKS_FILE, b"checks = []\n")],
    )?;
    assert!(required_checks_command(&invalid, file, false, false, &Gh::new(github)).is_err());
    Ok(())
}

#[test]
fn the_command_reports_gh_failures() -> Result<(), String> {
    let root = workspace("required-denied")?;
    let file = Path::new(REQUIRED_CHECKS_FILE);
    let denied = required_checks_command(&root, file, true, false, &Gh::new(|_| out(1, "")));
    assert!(denied.is_err_and(|e| e.contains("administrator rights")));
    Ok(())
}
