//! Contract tests for the `miri` guardrail (contracts/xtask-cli.md `miri`, data-model.md
//! `miri-toolchain`), through `check` with a fake runner.

use crate::temp;

use std::sync::Mutex;

use crate::locked::locked;
use std::path::{Path, PathBuf};

use xtask::{GuardrailName, Outcome, Report, ToolError, ToolOutput, ToolRunner, check};

use temp::temp_workspace;

/// Records every command; fails `miri --version` when `installed` is false and `miri test` for the
/// crates in `failing`.
struct Recorder {
    installed: bool,
    failing: &'static [&'static str],
    calls: Mutex<Vec<String>>,
}

impl Recorder {
    fn new(installed: bool, failing: &'static [&'static str]) -> Self {
        Self {
            installed,
            failing,
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ToolRunner for Recorder {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        locked(&self.calls).push(format!("{program} {}", args.join(" ")));
        let fails = match args {
            [_, "miri", "--version"] => !self.installed,
            _ => args.iter().any(|arg| self.failing.contains(arg)),
        };
        Ok(ToolOutput {
            status: i32::from(fails),
            stdout: String::new(),
            stderr: if fails {
                "error: Undefined Behavior: dangling pointer".to_owned()
            } else {
                String::new()
            },
        })
    }
}

const ALLOWLIST: &[u8] =
    b"[[unsafe]]\ncrate = \"adapter-b\"\nmodule = \"ffi\"\nreason = \"FFI\"\nplan = \"plan.md\"\n\
[[unsafe]]\ncrate = \"adapter-a\"\nmodule = \"sys\"\nreason = \"FFI\"\nplan = \"plan.md\"\n\
[[unsafe]]\ncrate = \"adapter-b\"\nmodule = \"io\"\nreason = \"FFI\"\nplan = \"plan.md\"\n";
const MANIFEST: &[u8] =
    b"[workspace]\nmembers = []\n[workspace.metadata.xtask]\nmiri-toolchain = \"nightly-2026-12-14\"\n";

fn workspace(name: &str, manifest: &[u8]) -> Result<PathBuf, String> {
    temp_workspace(
        name,
        &[
            ("allowlist.toml", ALLOWLIST),
            ("plan.md", b"# plan\n"),
            ("Cargo.toml", manifest),
        ],
    )
}

fn miri(report: &Report) -> Option<&Outcome> {
    report
        .results()
        .iter()
        .find(|r| r.name == GuardrailName::Miri)
        .map(|r| &r.outcome)
}

fn failure_text(outcome: Option<&Outcome>) -> String {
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
fn each_allowlisted_crate_runs_once_under_the_pinned_nightly() -> Result<(), String> {
    let root = workspace("miri-pass", MANIFEST)?;
    let runner = Recorder::new(true, &[]);
    let report = check(&root, &[GuardrailName::Miri], &runner);
    assert_eq!(miri(&report), Some(&Outcome::Passed), "{}", report.render());
    assert_eq!(
        locked(&runner.calls).clone(),
        vec![
            "cargo +nightly-2026-12-14 miri --version",
            "cargo +nightly-2026-12-14 miri test --locked -p adapter-a",
            "cargo +nightly-2026-12-14 miri test --locked -p adapter-b",
        ]
    );
    Ok(())
}

/// The allowlist names a crate by its folder under `crates/`; Miri is given that crate's package
/// name, which may differ (`crates/sdk` is the package `whispercms`).
#[test]
fn a_crate_is_run_by_the_package_name_of_its_folder() -> Result<(), String> {
    let root = temp_workspace(
        "miri-package-name",
        &[
            (
                "allowlist.toml",
                b"[[unsafe]]\ncrate = \"sdk\"\nmodule = \"wasm\"\nreason = \"FFI\"\nplan = \"plan.md\"\n",
            ),
            ("plan.md", b"# plan\n"),
            ("Cargo.toml", MANIFEST),
            (
                "crates/sdk/Cargo.toml",
                b"[package]\nname = \"whispercms\"\nversion = \"0.1.0\"\n",
            ),
        ],
    )?;
    let runner = Recorder::new(true, &[]);
    let report = check(&root, &[GuardrailName::Miri], &runner);
    assert_eq!(miri(&report), Some(&Outcome::Passed), "{}", report.render());
    assert_eq!(
        locked(&runner.calls).last().cloned(),
        Some("cargo +nightly-2026-12-14 miri test --locked -p whispercms".to_owned())
    );
    Ok(())
}

#[test]
fn undefined_behavior_fails_naming_the_crate_with_miris_report() -> Result<(), String> {
    let root = workspace("miri-ub", MANIFEST)?;
    let text = failure_text(miri(&check(
        &root,
        &[GuardrailName::Miri],
        &Recorder::new(true, &["adapter-b"]),
    )));
    assert!(
        text.contains("miri: undefined behavior|adapter-b|"),
        "{text}"
    );
    assert!(text.contains("dangling pointer"), "{text}");
    assert!(!text.contains("adapter-a"), "{text}");
    Ok(())
}

#[test]
fn a_missing_miri_fails_with_the_install_command() -> Result<(), String> {
    let root = workspace("miri-missing", MANIFEST)?;
    let text = failure_text(miri(&check(
        &root,
        &[GuardrailName::Miri],
        &Recorder::new(false, &[]),
    )));
    assert!(
        text.contains("rustup toolchain install nightly-2026-12-14 --component miri"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_missing_or_malformed_toolchain_fails_naming_the_key() -> Result<(), String> {
    for (name, manifest) in [
        ("miri-no-key", &b"[workspace]\nmembers = []\n"[..]),
        (
            "miri-bad-key",
            &b"[workspace.metadata.xtask]\nmiri-toolchain = \"nightly\"\n"[..],
        ),
        (
            "miri-bad-date",
            &b"[workspace.metadata.xtask]\nmiri-toolchain = \"nightly-2026_12_14\"\n"[..],
        ),
        (
            "miri-short-date",
            &b"[workspace.metadata.xtask]\nmiri-toolchain = \"nightly-2026-12-1\"\n"[..],
        ),
        (
            "miri-not-string",
            &b"[workspace.metadata.xtask]\nmiri-toolchain = 1\n"[..],
        ),
    ] {
        let root = workspace(name, manifest)?;
        let text = failure_text(miri(&check(
            &root,
            &[GuardrailName::Miri],
            &Recorder::new(true, &[]),
        )));
        assert!(text.contains("miri-toolchain"), "{name}: {text}");
    }
    Ok(())
}

#[test]
fn an_unreadable_manifest_is_a_failure() -> Result<(), String> {
    let root = temp_workspace(
        "miri-no-manifest",
        &[("allowlist.toml", ALLOWLIST), ("plan.md", b"# plan\n")],
    )?;
    let text = failure_text(miri(&check(
        &root,
        &[GuardrailName::Miri],
        &Recorder::new(true, &[]),
    )));
    assert!(text.contains("miri: settings|Cargo.toml|"), "{text}");
    Ok(())
}

/// contracts/allowlist-format.md, `no_miri`: only a crate of which each entry has a reason is left out, and what
/// is left out is said.
#[test]
fn a_crate_that_miri_cannot_check_is_left_out_and_named() -> Result<(), String> {
    let entry = |name: &str, module: &str, rest: &str| {
        format!(
            "[[unsafe]]\ncrate = \"{name}\"\nmodule = \"{module}\"\nreason = \"FFI\"\nplan = \"plan.md\"\n{rest}"
        )
    };
    let run = |name: &str, entries: &[String]| {
        let allowlist = entries.concat();
        let files: [(&str, &[u8]); 3] = [
            ("allowlist.toml", allowlist.as_bytes()),
            ("plan.md", b"# plan\n"),
            ("Cargo.toml", MANIFEST),
        ];
        temp_workspace(name, &files).map(|root| {
            let runner = Recorder::new(true, &["adapter-c"]);
            let report = check(&root, &[GuardrailName::Miri], &runner);
            let calls = locked(&runner.calls).clone();
            (miri(&report).cloned(), calls)
        })
    };
    let why = "no_miri = \"it calls C\"\n";
    let (sys, ffi) = (
        entry("adapter-a", "sys", why),
        entry("adapter-b", "ffi", ""),
    );

    let (outcome, calls) = run("miri-left-out", &[sys.clone(), ffi.clone()])?;
    let said = "not checked: `sys` of `adapter-a`: it calls C".to_owned();
    assert_eq!(outcome, Some(Outcome::PassedWith(vec![said.clone()])));
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[1].ends_with("-p adapter-b"), "{calls:?}");

    // Another module of the crate can be checked, so the crate is.
    let (outcome, calls) = run("miri-half", &[sys.clone(), entry("adapter-a", "io", "")])?;
    assert_eq!(outcome, Some(Outcome::Passed));
    assert!(calls[1].ends_with("-p adapter-a"), "{calls:?}");

    // What fails is not hidden by it.
    let (outcome, _) = run(
        "miri-and-fails",
        &[sys.clone(), entry("adapter-c", "io", "")],
    )?;
    assert!(failure_text(outcome.as_ref()).contains("adapter-c"));

    let (outcome, calls) = run("miri-none", &[sys])?;
    let none = format!("no [[unsafe]] entries that Miri can check in allowlist.toml; {said}");
    assert_eq!(outcome, Some(Outcome::NotApplicable(none)));
    assert!(calls.is_empty(), "{calls:?}");
    Ok(())
}
