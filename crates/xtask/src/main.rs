//! `cargo xtask`: runs the workspace's local guardrails (contracts/xtask-cli.md).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use xtask::{BANNED_CORE_CRATES, GuardrailName, ProcessRunner, check_with};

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
        /// The workspace to check; defaults to this repository.
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
}

const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let Command::Check { only, workspace } = Cli::parse().command;
    let root = workspace.unwrap_or_else(repository_root);
    if !root.is_dir() {
        eprintln!(
            "error: the workspace `{}` is not a directory\n\nFor more information, try '--help'.",
            root.display()
        );
        return ExitCode::from(USAGE_ERROR);
    }
    let selected: Vec<GuardrailName> = if only.is_empty() {
        GuardrailName::ALL.to_vec()
    } else {
        only
    };
    let mut stdout = std::io::stdout();
    let report = check_with(
        &root,
        &selected,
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
