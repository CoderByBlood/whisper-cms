//! The `whisper` binary: the composition root of WhisperCMS. It parses the command line and, as
//! later features add commands, wires adapters into the application's use cases.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// The command line (contracts/whisper-cli.md).
#[derive(Parser)]
#[command(
    version,
    about,
    subcommand_required = true,
    arg_required_else_help = false
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// The commands. Each later feature adds one variant without changing the existing ones.
#[derive(Subcommand)]
enum Command {}

fn main() -> ExitCode {
    // `Command` has no variants yet, so parsing never succeeds: it ends with help or the version
    // (status 0) or a usage error (status 2). Adding the first command makes this pattern
    // refutable, which is where its dispatch goes. The status is returned rather than passed to
    // `process::exit`, so the process ends normally on every platform (coverage data is written
    // at a normal exit).
    let Err(error) = Cli::try_parse();
    // A closed standard stream must not change the status.
    let _ = error.print();
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(2))
}
