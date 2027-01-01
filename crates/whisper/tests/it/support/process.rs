//! Runs the built `whisper` binary with a clean environment, for this crate's process tests.

use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Every environment variable `whisper` reads; tests start with none of them set.
pub const VARIABLES: [&str; 10] = [
    "WHISPER_LOG",
    "WHISPER_LOG_FORMAT",
    "WHISPER_OTLP_ENDPOINT",
    "WHISPER_OTLP_SPANS",
    "WHISPER_OTLP_ALLOW_INSECURE_REMOTE",
    "WHISPER_SETTINGS",
    "WHISPER_SITE_DIR",
    "WHISPER_REPOSITORY",
    "WHISPER_LISTEN",
    "WHISPER_ENVIRONMENT",
];

/// The variables that the default places of settings and keys, and Git, read, so that no test touches the real
/// user's files; tests that need them set them to temporary directories.
pub const LOCATIONS: [&str; 8] = [
    "HOME",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
];

/// The variables that name a proxy: the machine that runs the tests may have one.
const PROXIES: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
];

/// A `whisper` command with `args`, the variables in `env`, and none of the others.
pub fn command(args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_whisper"));
    command.args(args);
    for variable in VARIABLES.iter().chain(&LOCATIONS).chain(&PROXIES) {
        command.env_remove(variable);
    }
    command.env("NO_COLOR", "1");
    command.envs(env.iter().copied());
    command
}

/// Has `command`, which a test kills while it may be ending, write what it covered into `folder`, which
/// nobody reads: the file that a program was killed in cannot be read, and then no coverage can be.
pub fn to_be_killed<'a>(command: &'a mut Command, folder: &Path) -> &'a mut Command {
    command.env("LLVM_PROFILE_FILE", folder.join("killed.profraw"))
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
