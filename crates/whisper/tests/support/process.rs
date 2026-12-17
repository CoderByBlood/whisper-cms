//! Runs the built `whisper` binary with a clean environment, for this crate's process tests.

use std::process::{Command, Output, Stdio};

/// Every environment variable `whisper` reads; tests start with none of them set.
pub const VARIABLES: [&str; 5] = [
    "WHISPER_LOG",
    "WHISPER_LOG_FORMAT",
    "WHISPER_OTLP_ENDPOINT",
    "WHISPER_OTLP_SPANS",
    "WHISPER_OTLP_ALLOW_INSECURE_REMOTE",
];

/// A `whisper` command with `args`, the variables in `env`, and none of the others.
pub fn command(args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_whisper"));
    command.args(args);
    for variable in VARIABLES {
        command.env_remove(variable);
    }
    command.env("NO_COLOR", "1");
    command.envs(env.iter().copied());
    command
}

/// Runs `whisper` and collects its output.
pub fn run(args: &[&str], env: &[(&str, &str)]) -> Result<Output, String> {
    command(args, env)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())
}

/// The bytes as text.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
