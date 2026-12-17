//! `whisper validate`: checks the configuration and reports every problem
//! (contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::PathBuf;

use adapter_config::TomlFiles;
use application::configuration::{Invalid, Problem, load, load_site};
use application::telemetry::Metrics;
use domain::configuration::{Fingerprint, SITE_CONFIGURATION_FILE};

use crate::cli::{ReportFormat, ValidateArgs};
use crate::instance::{current_directory, overrides, settings_location};
use crate::report::{self, ExitStatus};

/// The files read and the site configuration's fingerprint, or every problem found.
type Outcome = Result<(Vec<PathBuf>, Fingerprint), Invalid>;

/// Runs `validate` and writes its report.
pub fn run(args: &ValidateArgs, metrics: &impl Metrics) -> ExitStatus {
    let base = current_directory();
    let outcome = match &args.site {
        Some(repository) => {
            let repository = base.join(repository);
            load_site(&TomlFiles, metrics, &repository).map(|(_, fingerprint)| {
                (vec![repository.join(SITE_CONFIGURATION_FILE)], fingerprint)
            })
        }
        None => match settings_location(args.instance.settings.as_deref(), &base) {
            Ok(location) => load(
                &TomlFiles,
                metrics,
                &location,
                &overrides(&args.instance, base),
            )
            .map(|loaded| (loaded.files, loaded.fingerprint)),
            Err(error) => return crate::fail(&error, ExitStatus::Usage),
        },
    };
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
        Ok((files, fingerprint)) => {
            let mut text = String::new();
            for file in files {
                let _ = writeln!(text, "checked {}", file.display());
            }
            let _ = write!(text, "configuration is valid\nfingerprint {fingerprint}\n");
            let _ = io::stdout().write_all(text.as_bytes());
        }
        Err(invalid) => {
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
            text.push_str(&report::render(invalid));
            let _ = io::stderr().write_all(text.as_bytes());
        }
    }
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

/// The JSON report, format 1.
fn json(outcome: &Outcome) -> serde_json::Value {
    match outcome {
        Ok((files, fingerprint)) => serde_json::json!({
            "format": 1,
            "valid": true,
            "fingerprint": fingerprint.to_string(),
            "files": files
                .iter()
                .map(|file| serde_json::json!({
                    "path": file.display().to_string(),
                    "problems": [],
                    "omitted": 0,
                }))
                .collect::<Vec<_>>(),
        }),
        Err(invalid) => serde_json::json!({
            "format": 1,
            "valid": false,
            "fingerprint": null,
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
