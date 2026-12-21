//! `whisper extension test`: runs test files against a built plugin, as a server would run it
//! (specs/024-extension-sdk/contracts/whisper-cli.md, contracts/test-file.md, research R12).

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use adapter_config::{PackageFolder, TomlFiles, test_file};
use adapter_sandbox::{MemoryStates, WasmSandbox};
use adapter_wasm::WasmModules;
use application::extensions::{
    CheckError, StepReport, TrialLoadPorts, TrialPorts, TrialReport, load_trial, run_trial,
};
use application::telemetry::Metrics;
use serde_json::{Map, Value, json};

use super::report::{Done, Refusal};
use super::resolved;
use crate::cli::ExtensionTestArgs;
use crate::instance::current_directory;
use crate::report::ExitStatus;

/// What `FILE` is when it reads standard input.
const STANDARD_INPUT: &str = "-";

/// A test file, as people know it, and its text.
struct Source {
    shown: String,
    text: String,
}

/// Runs the tests.
pub fn run(args: &ExtensionTestArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let project =
        resolved(&args.project).map_err(|error| Refusal::no_folder(&args.project, &error))?;
    let folder = args.package.as_ref().map_or_else(
        || project.join("package"),
        |package| current_directory().join(package),
    );
    let (modules, sandbox) = (WasmModules::default(), WasmSandbox::default());
    let load = TrialLoadPorts {
        files: &PackageFolder,
        documents: &TomlFiles,
        modules: &modules,
        sandbox: &sandbox,
    };
    let package = load_trial(&load, &folder).map_err(|error| match error {
        CheckError::NotFound => Refusal::new(
            ExitStatus::NoInput,
            "not-built",
            format!(
                "{}: there is no built package; build it first: whisper extension build",
                folder.display()
            ),
        ),
        error => Refusal::of_check(&folder, error),
    })?;
    let sources = sources(&project, &args.files)?;
    let mut problems = String::new();
    let mut files = Vec::new();
    for source in sources {
        match test_file(&source.text, package.manifest()) {
            Ok(file) => files.push((source.shown, file)),
            Err(found) => {
                for problem in found {
                    let _ = writeln!(problems, "{}:{problem}", source.shown);
                }
            }
        }
    }
    if !problems.is_empty() {
        let message = format!("the tests are refused:\n{}", problems.trim_end());
        return Err(Refusal::new(
            ExitStatus::InvalidInput,
            "invalid-test-file",
            message,
        ));
    }
    let ports = TrialPorts {
        sandbox: &sandbox,
        states: MemoryStates::default,
        metrics,
    };
    let results: Vec<(String, Vec<TrialReport>)> = files
        .iter()
        .map(|(shown, file)| (shown.clone(), run_trial(&ports, &package, file)))
        .collect();
    let passed = results
        .iter()
        .all(|(_, reports)| reports.iter().all(TrialReport::passed));
    Ok(Done {
        text: text(&results),
        outcome: if passed { "passed" } else { "failed" },
        fields: json!({
            "passed": passed,
            "files": results.iter().map(|(shown, reports)| json!({
                "file": shown,
                "tests": reports.iter().map(trial_json).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }),
    })
}

/// The test files that `files` names, or else those in the project's `tests` folder in name
/// order.
fn sources(project: &Path, files: &[PathBuf]) -> Result<Vec<Source>, Refusal> {
    let named = if files.is_empty() {
        let tests = project.join("tests");
        let mut found: Vec<PathBuf> = fs::read_dir(&tests)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect();
        found.sort();
        if found.is_empty() {
            return Err(Refusal::new(
                ExitStatus::NoInput,
                "no-tests",
                format!(
                    "{}: there are no test files (`*.toml`); write one as docs/extensions.md \
                     shows, or name one",
                    tests.display()
                ),
            ));
        }
        found
            .into_iter()
            .map(|path| {
                let shown = path
                    .strip_prefix(project)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                (path, shown.replace('\\', "/"))
            })
            .collect()
    } else {
        files
            .iter()
            .map(|path| (current_directory().join(path), path.display().to_string()))
            .collect::<Vec<_>>()
    };
    named
        .into_iter()
        .map(|(path, shown)| {
            let text = if shown == STANDARD_INPUT {
                let mut text = String::new();
                io::stdin().read_to_string(&mut text).map(|_| text)
            } else {
                fs::read_to_string(&path)
            };
            let shown = if shown == STANDARD_INPUT {
                "standard input".to_owned()
            } else {
                shown
            };
            text.map(|text| Source {
                shown: shown.clone(),
                text,
            })
            .map_err(|error| {
                let status = if error.kind() == io::ErrorKind::NotFound {
                    ExitStatus::NoInput
                } else {
                    ExitStatus::InvalidInput
                };
                Refusal::new(
                    status,
                    "unreadable-test-file",
                    format!("{shown}: the test file cannot be read: {error}"),
                )
            })
        })
        .collect()
}

/// The report for people: each file, each test with `ok` or `FAIL`, each difference, and the
/// count.
fn text(results: &[(String, Vec<TrialReport>)]) -> String {
    let mut text = String::new();
    let (mut tests, mut failed) = (0, 0);
    for (shown, reports) in results {
        let _ = writeln!(text, "{shown}");
        for report in reports {
            tests += 1;
            let passed = report.passed();
            failed += usize::from(!passed);
            let mark = if passed { "ok  " } else { "FAIL" };
            let _ = writeln!(text, "  {mark}  {}", report.name);
            for step in &report.steps {
                for difference in &step.differences {
                    let _ = writeln!(text, "        {} {difference}", step_name(step));
                }
            }
        }
    }
    let tests_word = if tests == 1 { "test" } else { "tests" };
    let _ = writeln!(text, "{tests} {tests_word}, {failed} failed");
    text
}

/// `start`, or the step's number and event, such as `step 1 (request.received)`.
fn step_name(step: &StepReport) -> String {
    step.send.map_or_else(
        || "start".to_owned(),
        |event| format!("step {} ({})", step.step, event.as_str()),
    )
}

/// The JSON of a test (docs/schemas/extension-test.schema.json).
fn trial_json(report: &TrialReport) -> Value {
    json!({
        "name": report.name,
        "passed": report.passed(),
        "steps": report.steps.iter().map(step_json).collect::<Vec<_>>(),
    })
}

fn step_json(step: &StepReport) -> Value {
    let result = &step.result;
    let counts = |pairs: Vec<(&str, u64)>| -> Map<String, Value> {
        pairs
            .into_iter()
            .map(|(name, count)| (name.to_owned(), json!(count)))
            .collect()
    };
    json!({
        "step": step.step,
        "send": step.send.map_or("start", |event| event.as_str()),
        "outcome": result.outcome.as_str(),
        "fault": result.fault,
        "work": result.work,
        "lines": result.lines.iter().map(|line| json!({
            "level": line.level.as_str(),
            "text": line.text,
        })).collect::<Vec<_>>(),
        "lines_left_out": result.lines_left_out,
        "denied": counts(result.denied.iter().map(|(one, count)| (one.as_str(), *count)).collect()),
        "out_of_phase": counts(
            result.out_of_phase.iter().map(|(one, count)| (one.as_str(), *count)).collect()
        ),
        "differences": step.differences.iter().map(|difference| json!({
            "field": difference.field,
            "expected": difference.expected,
            "found": difference.found,
        })).collect::<Vec<_>>(),
    })
}
