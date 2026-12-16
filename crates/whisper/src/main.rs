//! The `whisper` binary: the composition root of WhisperCMS. It parses the command line and, as
//! later features add commands, wires adapters into the application's use cases.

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
    command: Option<Command>,
}

/// The commands. Each later feature adds one variant without changing the existing ones.
#[derive(Subcommand)]
enum Command {}

fn main() {
    // `Command` has no variants yet, so parsing always ends the process: with help or the version
    // (status 0) or with a usage error (status 2). Adding the first command makes this pattern
    // refutable, which is where its dispatch goes.
    let None = Cli::parse().command;
}
