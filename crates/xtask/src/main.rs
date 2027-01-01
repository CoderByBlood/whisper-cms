//! `cargo xtask`: the workspace's local guardrails and the commands CI runs
//! (specs/001-workspace-guardrails/contracts/xtask-cli.md, specs/002-ci-pipeline/contracts/xtask-cli.md).

use std::io::Write;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use xtask::{
    BANNED_CORE_CRATES, BenchmarksError, DefaultTheme, GuardrailName, Part, ProcessRunner, Quarter,
    REQUIRED_CHECKS_FILE, ScheduledJob, benchmarks_command, check_with, coverage_export_command,
    coverage_merge_command, default_theme_command, mutants_command, reference_command,
    required_checks_command, scheduled_command,
};

/// WhisperCMS development tasks.
#[derive(Parser)]
#[command(name = "cargo xtask", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the guardrails and report each as PASS, FAIL, or N/A.
    Check {
        /// Run only these guardrails (repeatable).
        #[arg(long, value_enum, num_args = 1..)]
        only: Vec<GuardrailName>,
        /// Run every guardrail but these (repeatable).
        #[arg(long, value_enum, num_args = 1.., conflicts_with = "only")]
        except: Vec<GuardrailName>,
        /// Run one part of the tests, such as `2/3`: only with `--only tests`, `--only performance`, or both.
        #[arg(long, requires = "only")]
        part: Option<Part>,
        /// The workspace to check; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Time the benchmarks, or compare what they cost with another commit (on Linux).
    Benchmarks {
        /// The commit to compare with, such as `main`; without it, only times are given.
        #[arg(long)]
        base: Option<String>,
        /// Benchmarks or groups, such as `rendering`; all without one.
        names: Vec<String>,
        /// The workspace; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Export or merge coverage across platforms.
    #[command(subcommand)]
    Coverage(Coverage),
    /// Make the package of the default theme from the starter of themes, or check it.
    DefaultTheme {
        /// `build` makes it anew, for its publisher to sign; `check` runs what the merge gates run of it.
        #[arg(value_enum)]
        action: ThemeAction,
        /// The workspace; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Run a scheduled job against this checkout and keep its tracking issue.
    Scheduled {
        /// The job to run.
        #[command(subcommand)]
        job: Job,
        /// The link written to the tracking issue.
        #[arg(long, global = true, default_value = "a run started by hand")]
        run_url: String,
        /// Print what would be done to the tracking issue instead of calling `gh`.
        #[arg(long, global = true)]
        dry_run: bool,
        /// The workspace; defaults to this repository.
        #[arg(long, global = true)]
        workspace: Option<PathBuf>,
    },
    /// Change the code on purpose, one small change at a time, and list the changes that no test notices.
    /// It takes hours: `--part 1/500` gives a sample.
    Mutants {
        /// The quarter of the source files to change, from 1 to 4.
        #[arg(long)]
        quarter: Quarter,
        /// The part of the quarter to test, such as `2/5`.
        #[arg(long)]
        part: Part,
        /// The workspace; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Run the reference tests: the sites on the reference machine, and their visitors on this computer.
    Reference {
        /// Parts of the names of tests; all without one.
        names: Vec<String>,
        /// Who the machine lets in with SSH, such as `timing@` and its address; without it, `REFERENCE_MACHINE`.
        #[arg(long)]
        machine: Option<String>,
        /// The workspace; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Show or apply the checks `main` requires (needs administrator rights to apply).
    RequiredChecks {
        /// `show` compares the file with the ruleset; `apply` writes the file to the ruleset.
        #[arg(value_enum)]
        action: RequiredAction,
        /// Print the ruleset that would be written instead of writing it.
        #[arg(long)]
        dry_run: bool,
        /// The required-check list, relative to the repository.
        #[arg(long, default_value = REQUIRED_CHECKS_FILE)]
        file: PathBuf,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ThemeAction {
    Build,
    Check,
}

#[derive(Clone, Copy, Subcommand)]
enum Job {
    /// Audit the dependencies.
    Audit,
    /// Report what the parts of `cargo xtask mutants` found.
    Mutants {
        /// The quarter that was tested.
        #[arg(long)]
        quarter: Quarter,
        /// How many parts it was tested in; the results of each must be there.
        #[arg(long)]
        parts: NonZeroU16,
    },
    /// Report what `cargo xtask reference` found.
    Reference,
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum RequiredAction {
    Show,
    Apply,
}

#[derive(Subcommand)]
enum Coverage {
    /// Export the coverage of the last test run, by source region.
    Export {
        /// The file to write.
        #[arg(long)]
        output: PathBuf,
        /// The workspace; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Merge exports and require 100 % of lines, regions, and functions.
    Merge {
        /// The exports to merge.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Check {
            only,
            except,
            part,
            workspace,
        } => check(only, &except, part, workspace),
        Command::Benchmarks {
            base,
            names,
            workspace,
        } => benchmarks(base.as_deref(), &names, workspace),
        Command::Coverage(Coverage::Export { output, workspace }) => {
            finish(coverage_export_command(
                &workspace.unwrap_or_else(repository_root),
                &output,
                std::env::consts::OS,
                &ProcessRunner,
            ))
        }
        Command::Coverage(Coverage::Merge { files }) => finish(coverage_merge_command(
            &files.iter().map(PathBuf::as_path).collect::<Vec<_>>(),
        )),
        Command::Scheduled {
            job,
            run_url,
            dry_run,
            workspace,
        } => finish(scheduled_command(
            match job {
                Job::Audit => ScheduledJob::Audit,
                Job::Mutants { quarter, parts } => ScheduledJob::Mutants { quarter, parts },
                Job::Reference => ScheduledJob::Reference,
            },
            &workspace.unwrap_or_else(repository_root),
            &run_url,
            dry_run,
            &ProcessRunner,
        )),
        Command::Mutants {
            quarter,
            part,
            workspace,
        } => finish(mutants_command(
            &workspace.unwrap_or_else(repository_root),
            quarter,
            part,
            &ProcessRunner,
        )),
        Command::Reference {
            names,
            machine,
            workspace,
        } => finish(reference_command(
            &workspace.unwrap_or_else(repository_root),
            { machine }
                .or_else(|| std::env::var("REFERENCE_MACHINE").ok())
                .as_deref(),
            &names,
            &ProcessRunner,
        )),
        Command::DefaultTheme { action, workspace } => {
            let what = match action {
                ThemeAction::Build => DefaultTheme::Build,
                ThemeAction::Check => DefaultTheme::Check,
            };
            finish(default_theme_command(
                &workspace.unwrap_or_else(repository_root),
                what,
                &ProcessRunner,
            ))
        }
        Command::RequiredChecks {
            action,
            dry_run,
            file,
        } => finish(required_checks_command(
            &repository_root(),
            &file,
            action == RequiredAction::Apply,
            dry_run,
            &ProcessRunner,
        )),
    }
}

/// Prints a command's result: success to standard output with status 0, failure to standard
/// error with status 1.
fn finish(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Prints the benchmarks' times or comparison; wrong arguments exit with status 2.
fn benchmarks(base: Option<&str>, names: &[String], workspace: Option<PathBuf>) -> ExitCode {
    let root = workspace.unwrap_or_else(repository_root);
    match benchmarks_command(&root, base, names, std::env::consts::OS, &ProcessRunner) {
        Err(BenchmarksError::Usage(message)) => {
            eprintln!("error: {message}\n\nFor more information, try '--help'.");
            ExitCode::from(USAGE_ERROR)
        }
        Err(BenchmarksError::Failed(message)) => finish(Err(message)),
        Ok(text) => finish(Ok(text)),
    }
}

fn check(
    only: Vec<GuardrailName>,
    except: &[GuardrailName],
    part: Option<Part>,
    workspace: Option<PathBuf>,
) -> ExitCode {
    let whole =
        |name: &GuardrailName| !matches!(name, GuardrailName::Tests | GuardrailName::Performance);
    if part.is_some() && only.iter().any(whole) {
        eprintln!(
            "error: only `tests` and `performance` have parts\n\nFor more information, try '--help'."
        );
        return ExitCode::from(USAGE_ERROR);
    }
    let root = workspace.unwrap_or_else(repository_root);
    if !root.is_dir() {
        eprintln!(
            "error: the workspace `{}` is not a directory\n\nFor more information, try '--help'.",
            root.display()
        );
        return ExitCode::from(USAGE_ERROR);
    }
    let selected: Vec<GuardrailName> = if only.is_empty() {
        GuardrailName::ALL
            .into_iter()
            .filter(|name| !except.contains(name))
            .collect()
    } else {
        only
    };
    let mut stdout = std::io::stdout();
    let report = check_with(
        &root,
        &selected,
        part,
        &ProcessRunner,
        BANNED_CORE_CRATES,
        |result| {
            // A closed standard output must not stop the run; the exit status still reports it.
            let _ = stdout.write_all(result.render().as_bytes());
            let _ = stdout.flush();
        },
    );
    let _ = stdout.write_all(report.summary().as_bytes());
    if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The repository that contains this crate.
fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
