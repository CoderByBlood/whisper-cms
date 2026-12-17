//! The command line (contracts/whisper-cli.md).

use adapter_telemetry::{LogFilter, LogFormat};
use clap::{Args, Parser, Subcommand, ValueEnum};

/// The command line: global diagnostic options and one command.
#[derive(Parser)]
#[command(
    version,
    about,
    subcommand_required = true,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Which diagnostics to show: `<level>` or `<target>=<level>`, comma-separated; levels are
    /// off, error, warn, info, debug, trace.
    #[arg(long, global = true, env = "WHISPER_LOG", value_name = "FILTER")]
    pub log: Option<LogFilter>,

    /// How diagnostics are written to standard error.
    #[arg(long, global = true, env = "WHISPER_LOG_FORMAT", value_name = "FORMAT")]
    pub log_format: Option<LogFormat>,

    /// Push metrics to the OTLP/HTTP collector at this address, such as
    /// <http://localhost:4318>. Off when not given.
    #[arg(long, global = true, env = "WHISPER_OTLP_ENDPOINT", value_name = "URL")]
    pub otlp_endpoint: Option<String>,

    /// Push spans to the collector as well as metrics.
    #[arg(long, global = true, env = "WHISPER_OTLP_SPANS")]
    pub otlp_spans: bool,

    /// Allow a collector on another host, though telemetry then crosses the network unencrypted.
    #[arg(long, global = true, env = "WHISPER_OTLP_ALLOW_INSECURE_REMOTE")]
    pub otlp_allow_insecure_remote: bool,

    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands. Each later feature adds variants without changing the existing ones.
#[derive(Subcommand)]
pub enum Command {
    /// Exercises diagnostics, metrics, and error reporting; for testing.
    #[command(hide = true)]
    SelfTest(SelfTestArgs),
}

impl Command {
    /// The command's name, as typed.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SelfTest(_) => "self-test",
        }
    }
}

/// Options of `self-test`.
#[derive(Args)]
pub struct SelfTestArgs {
    /// Fail with this kind of error instead of passing.
    #[arg(long, value_name = "KIND")]
    pub fail: Option<FailKind>,
}

/// The kinds of failure `self-test` can simulate, one per exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FailKind {
    /// Invalid input (exit status 65).
    Input,
    /// Invalid configuration (exit status 78).
    Configuration,
    /// An unavailable external resource (exit status 69).
    Unavailable,
    /// An internal error (exit status 1).
    Internal,
}
