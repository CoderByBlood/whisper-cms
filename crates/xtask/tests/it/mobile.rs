//! Contract tests for the guardrails `mobile-android` and `mobile-ios` (contracts/xtask-cli.md, data-model.md
//! `admin-client-crates`), through `check` with a fake runner.

use crate::temp;

use std::sync::Mutex;

use crate::locked::locked;
use std::path::Path;

use xtask::{
    GuardrailName, Outcome, Report, ToolError, ToolOutput, ToolRunner, check, toolchain_targets,
};

use temp::temp_workspace;

/// Records every command and fails `cargo build` for the targets in `failing`.
struct Recorder {
    failing: &'static [&'static str],
    missing: bool,
    calls: Mutex<Vec<String>>,
}

impl Recorder {
    fn new(failing: &'static [&'static str]) -> Self {
        Self {
            failing,
            missing: false,
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ToolRunner for Recorder {
    fn run(&self, program: &str, args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        locked(&self.calls).push(format!("{program} {}", args.join(" ")));
        if self.missing {
            return Err(ToolError::NotFound {
                program: program.to_owned(),
            });
        }
        let fails = args.iter().any(|arg| self.failing.contains(arg));
        Ok(ToolOutput {
            status: i32::from(fails),
            stdout: String::new(),
            stderr: if fails {
                "error[E0433]: failed to resolve".to_owned()
            } else {
                String::new()
            },
        })
    }
}

/// Both guardrails, which together build every mobile target.
const BOTH: [GuardrailName; 2] = [GuardrailName::MobileAndroid, GuardrailName::MobileIos];

/// A file of a scratch workspace: its path and contents.
type File<'a> = (&'a str, &'a [u8]);

const TOOLCHAIN: &[u8] =
    b"[toolchain]\nchannel = \"1.100.1\"\ntargets = [\"aarch64-apple-ios\", \"x86_64-linux-android\"]\n";
const MANIFEST: &[u8] =
    b"[workspace]\nmembers = []\n[workspace.metadata.xtask]\nadmin-client-crates = [\"domain\", \"application\"]\n";

fn outcome(report: &Report, name: GuardrailName) -> Option<&Outcome> {
    let result = report.results().iter().find(|r| r.name == name);
    result.map(|r| &r.outcome)
}

fn mobile(report: &Report) -> Option<&Outcome> {
    outcome(report, GuardrailName::MobileIos)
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
fn each_builds_the_targets_of_its_platform_with_every_admin_client_crate() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-pass",
        &[("Cargo.toml", MANIFEST), ("rust-toolchain.toml", TOOLCHAIN)],
    )?;
    let android = r#"cargo build --lib --locked --config profile.dev.package."*".opt-level=0 --target x86_64-linux-android -p domain -p application"#;
    let ios = r#"cargo build --lib --locked --config profile.dev.package."*".opt-level=0 --target aarch64-apple-ios -p domain -p application"#;
    let cases: [(&[GuardrailName], &[&str]); 3] = [
        (&BOTH, &[android, ios]),
        (&[GuardrailName::MobileAndroid], &[android]),
        (&[GuardrailName::MobileIos], &[ios]),
    ];
    for (names, commands) in cases {
        let runner = Recorder::new(&[]);
        let report = check(&root, names, &runner);
        for name in names {
            assert_eq!(
                outcome(&report, *name),
                Some(&Outcome::Passed),
                "{}",
                report.render()
            );
        }
        assert_eq!(*locked(&runner.calls), commands);
    }
    Ok(())
}

/// Every mobile target this repository pins is built by one of the two, whatever other machines leave out.
#[test]
fn together_they_build_every_mobile_target_of_this_repository() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let runner = Recorder::new(&[]);
    let _ = check(&root, &BOTH, &runner);
    let text = std::fs::read_to_string(root.join("rust-toolchain.toml"));
    let pinned =
        toolchain_targets(&text.map_err(|e| e.to_string())?).map_err(|e| format!("{e:?}"))?;
    let calls = locked(&runner.calls).clone();
    let built = |target: &String| {
        let argument = format!(" --target {target} ");
        calls.iter().filter(|call| call.contains(&argument)).count()
    };
    let counts: Vec<usize> = { pinned.iter() }
        .filter(|target| !target.starts_with("wasm32"))
        .map(built)
        .collect();
    assert_eq!(counts, [1; 5], "{calls:?}");
    Ok(())
}

/// The WebAssembly target that plugins are built for is pinned in the same file, but it is not a
/// mobile platform (specs/024-extension-sdk/research.md R2).
#[test]
fn targets_that_are_not_android_or_ios_are_not_built() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-wasm",
        &[
            ("Cargo.toml", MANIFEST),
            (
                "rust-toolchain.toml",
                b"[toolchain]\ntargets = [\"aarch64-apple-ios\", \"wasm32-unknown-unknown\"]\n",
            ),
        ],
    )?;
    let runner = Recorder::new(&[]);
    let report = check(&root, &[GuardrailName::MobileIos], &runner);
    assert_eq!(
        mobile(&report),
        Some(&Outcome::Passed),
        "{}",
        report.render()
    );
    assert_eq!(
        locked(&runner.calls).clone(),
        vec![
            r#"cargo build --lib --locked --config profile.dev.package."*".opt-level=0 --target aarch64-apple-ios -p domain -p application"#
        ]
    );
    Ok(())
}

/// Only non-mobile targets: there is nothing for the guardrail to build.
#[test]
fn without_mobile_targets_the_guardrail_is_not_applicable() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-only-wasm",
        &[
            ("Cargo.toml", MANIFEST),
            (
                "rust-toolchain.toml",
                b"[toolchain]\ntargets = [\"wasm32-unknown-unknown\"]\n",
            ),
        ],
    )?;
    let report = check(&root, &BOTH, &Recorder::new(&[]));
    for (name, platform) in BOTH.into_iter().zip(["Android", "iOS"]) {
        assert!(
            matches!(outcome(&report, name), Some(Outcome::NotApplicable(reason)) if reason.contains(platform)),
            "{}",
            report.render()
        );
    }
    Ok(())
}

#[test]
fn a_failing_target_is_named_with_the_compiler_output() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-fail",
        &[("Cargo.toml", MANIFEST), ("rust-toolchain.toml", TOOLCHAIN)],
    )?;
    let report = check(&root, &BOTH, &Recorder::new(&["aarch64-apple-ios"]));
    let text = failure_text(mobile(&report));
    assert!(text.contains("mobile: build|aarch64-apple-ios|"), "{text}");
    assert!(text.contains("error[E0433]"), "{text}");
    assert!(!text.contains("x86_64-linux-android"), "{text}");
    Ok(())
}

#[test]
fn a_missing_cargo_is_a_failure() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-missing",
        &[("Cargo.toml", MANIFEST), ("rust-toolchain.toml", TOOLCHAIN)],
    )?;
    let runner = Recorder {
        missing: true,
        ..Recorder::new(&[])
    };
    let text = failure_text(mobile(&check(&root, &[GuardrailName::MobileIos], &runner)));
    assert!(text.contains("not found"), "{text}");
    Ok(())
}

#[test]
fn without_targets_the_guardrail_is_not_applicable() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-no-targets",
        &[
            ("Cargo.toml", MANIFEST),
            (
                "rust-toolchain.toml",
                b"[toolchain]\nchannel = \"1.100.1\"\n",
            ),
        ],
    )?;
    let report = check(&root, &[GuardrailName::MobileIos], &Recorder::new(&[]));
    assert!(
        matches!(mobile(&report), Some(Outcome::NotApplicable(reason)) if reason.contains("targets")),
        "{}",
        report.render()
    );
    Ok(())
}

#[test]
fn no_admin_client_crates_is_a_failure_naming_the_key() -> Result<(), String> {
    let root = temp_workspace(
        "mobile-no-crates",
        &[
            ("Cargo.toml", b"[workspace]\nmembers = []\n"),
            ("rust-toolchain.toml", TOOLCHAIN),
        ],
    )?;
    let text = failure_text(mobile(&check(
        &root,
        &[GuardrailName::MobileIos],
        &Recorder::new(&[]),
    )));
    assert!(text.contains("admin-client-crates"), "{text}");
    Ok(())
}

#[test]
fn unreadable_or_malformed_settings_are_failures() -> Result<(), String> {
    let cases: [(&str, &[File], &str); 4] = [
        (
            "mobile-no-manifest",
            &[("rust-toolchain.toml", TOOLCHAIN)],
            "Cargo.toml",
        ),
        (
            "mobile-no-toolchain",
            &[("Cargo.toml", MANIFEST)],
            "rust-toolchain.toml",
        ),
        (
            "mobile-bad-manifest",
            &[
                (
                    "Cargo.toml",
                    b"[workspace.metadata.xtask]\nadmin-client-crates = 3\n",
                ),
                ("rust-toolchain.toml", TOOLCHAIN),
            ],
            "admin-client-crates",
        ),
        (
            "mobile-bad-toolchain",
            &[
                ("Cargo.toml", MANIFEST),
                ("rust-toolchain.toml", b"[toolchain]\ntargets = 3\n"),
            ],
            "targets",
        ),
    ];
    for (name, files, expected) in cases {
        let root = temp_workspace(name, files)?;
        let text = failure_text(mobile(&check(
            &root,
            &[GuardrailName::MobileIos],
            &Recorder::new(&[]),
        )));
        assert!(text.contains("mobile: settings"), "{name}: {text}");
        assert!(text.contains(expected), "{name}: {text}");
    }
    Ok(())
}
