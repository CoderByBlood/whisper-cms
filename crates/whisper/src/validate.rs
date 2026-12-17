//! `whisper validate` and `whisper policy validate`: check the configuration and the policy, and
//! report every problem (contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::PathBuf;

use adapter_config::TomlFiles;
use adapter_policy::CedarEngine;
use application::configuration::{Invalid, Problem, load, load_site};
use application::policy::load_policy;
use application::telemetry::Metrics;
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE};
use domain::policy::PolicyFingerprint;

use crate::cli::{ReportFormat, ValidateArgs};
use crate::instance::{current_directory, overrides, settings_location};
use crate::report::ExitStatus;

/// What to check.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// The configuration, then the policy: `whisper validate`.
    All,
    /// Only the policy: `whisper policy validate`.
    Policy,
}

/// What was found valid.
struct Checked {
    /// The files read, in order.
    files: Vec<PathBuf>,
    /// The site configuration's fingerprint, when the configuration was checked.
    configuration: Option<Fingerprint>,
    /// The policy fingerprint.
    policy: PolicyFingerprint,
}

/// What was checked, or every problem found and what was invalid: `configuration` or `policy`.
type Outcome = Result<Checked, (Invalid, &'static str)>;

/// Runs `validate` or `policy validate` and writes its report.
pub fn run(args: &ValidateArgs, metrics: &impl Metrics, check: Check) -> ExitStatus {
    let base = current_directory();
    let site = match &args.site {
        Some(repository) => {
            let repository = base.join(repository);
            match check {
                Check::All => {
                    load_site(&TomlFiles, metrics, &repository).map(|(_, fingerprint)| {
                        let files = vec![repository.join(SITE_CONFIGURATION_FILE)];
                        (files, Some(fingerprint), repository)
                    })
                }
                Check::Policy => Ok((Vec::new(), None, repository)),
            }
        }
        None => match settings_location(args.instance.settings.as_deref(), &base) {
            Ok(location) => load(
                &TomlFiles,
                metrics,
                &location,
                &overrides(&args.instance, base),
            )
            .map(|loaded| {
                let repository = loaded.settings.site_directory().repository();
                let fingerprint = (check == Check::All).then_some(loaded.fingerprint);
                let files = if check == Check::All {
                    loaded.files
                } else {
                    Vec::new()
                };
                (files, fingerprint, repository)
            }),
            Err(error) => return crate::fail(&error, ExitStatus::Usage),
        },
    };
    let outcome: Outcome = site.map_err(|invalid| (invalid, "configuration")).and_then(
        |(files, configuration, repository)| {
            load_policy(&TomlFiles, &CedarEngine, metrics, &repository)
                .map(|policy| Checked {
                    files: files.into_iter().chain(policy.files).collect(),
                    configuration,
                    policy: policy.fingerprint,
                })
                .map_err(|invalid| (invalid, "policy"))
        },
    );
    let status = if outcome.is_ok() {
        ExitStatus::Success
    } else {
        ExitStatus::InvalidConfiguration
    };
    match args.format {
        ReportFormat::Human => human(&outcome),
        ReportFormat::Json => {
            let _ = writeln!(io::stdout(), "{}", json(&outcome));
        }
    }
    status
}

/// Writes the human report: the result on standard output, or the problems on standard error.
fn human(outcome: &Outcome) {
    match outcome {
        Ok(checked) => {
            let mut text = String::new();
            for file in &checked.files {
                let _ = writeln!(text, "checked {}", file.display());
            }
            match checked.configuration {
                Some(fingerprint) => {
                    let _ = write!(text, "configuration is valid\nfingerprint {fingerprint}\n");
                }
                None => text.push_str("policy is valid\n"),
            }
            let _ = writeln!(text, "policy fingerprint {}", checked.policy);
            let _ = io::stdout().write_all(text.as_bytes());
        }
        Err((invalid, subject)) => report_invalid(invalid, subject),
    }
}

/// Writes every problem in `invalid` to standard error, then the summary for `subject`.
pub fn report_invalid(invalid: &Invalid, subject: &str) {
    let mut text = String::new();
    for (file, problems) in &invalid.files {
        for problem in problems.iter() {
            text.push_str(&problem_lines(problem));
        }
        if problems.omitted() > 0 {
            let _ = writeln!(
                text,
                "… and {} more problems in {}",
                problems.omitted(),
                file.display()
            );
        }
    }
    let _ = writeln!(text, "error: {}", invalid.summary(subject));
    let _ = io::stderr().write_all(text.as_bytes());
}

/// One problem: its code and message, where it is, and what was expected and how to fix it.
fn problem_lines(problem: &Problem) -> String {
    let mut text = format!("error[{}]: {}\n", problem.code, problem.message);
    let place = problem.position.map_or_else(String::new, |position| {
        format!(":{}:{}", position.line, position.column)
    });
    let _ = writeln!(text, "  --> {}{place}", problem.file.display());
    for (label, value) in [("expected", &problem.expected), ("help", &problem.help)] {
        if let Some(value) = value {
            let _ = writeln!(text, "  = {label}: {value}");
        }
    }
    text
}

/// The JSON report, format 1. `fingerprint` is the configuration's for `validate` and the
/// policy's for `policy validate`.
fn json(outcome: &Outcome) -> serde_json::Value {
    match outcome {
        Ok(checked) => serde_json::json!({
            "format": 1,
            "valid": true,
            "fingerprint": checked
                .configuration
                .map_or_else(|| checked.policy.to_string(), |f| f.to_string()),
            "policy_fingerprint": checked.policy.to_string(),
            "files": checked.files
                .iter()
                .map(|file| serde_json::json!({
                    "path": file.display().to_string(),
                    "problems": [],
                    "omitted": 0,
                }))
                .collect::<Vec<_>>(),
        }),
        Err((invalid, _)) => serde_json::json!({
            "format": 1,
            "valid": false,
            "fingerprint": null,
            "policy_fingerprint": null,
            "files": invalid
                .files
                .iter()
                .map(|(file, problems)| serde_json::json!({
                    "path": file.display().to_string(),
                    "problems": problems.iter().map(problem_json).collect::<Vec<_>>(),
                    "omitted": problems.omitted(),
                }))
                .collect::<Vec<_>>(),
        }),
    }
}

fn problem_json(problem: &Problem) -> serde_json::Value {
    serde_json::json!({
        "code": problem.code.as_str(),
        "setting": problem.setting,
        "line": problem.position.map(|p| p.line),
        "column": problem.position.map(|p| p.column),
        "message": problem.message,
        "expected": problem.expected,
        "help": problem.help,
    })
}
