//! Running the programs of a toolchain, and writing what they need.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use application::extensions::ToolchainError;

/// Runs `program` with `args` in `folder`, without the environment variables `cleared`, and gives
/// what it wrote to its standard output. When it cannot be started, the error is `missing`; when it
/// fails, `failed` of what it wrote, its errors first.
pub fn run(
    program: &Path,
    args: &[&OsStr],
    folder: &Path,
    cleared: &[&str],
    missing: ToolchainError,
    failed: fn(String) -> ToolchainError,
) -> Result<Vec<u8>, ToolchainError> {
    let mut command = Command::new(program);
    command.args(args).current_dir(folder);
    for name in cleared {
        command.env_remove(name);
    }
    command.output().or(Err(missing)).and_then(|output| {
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(failed(written(&output)))
        }
    })
}

/// What a program wrote: its errors, then the rest.
fn written(output: &Output) -> String {
    let parts = [&output.stderr, &output.stdout].map(|bytes| String::from_utf8_lossy(bytes));
    let parts: Vec<&str> = parts
        .iter()
        .map(|part| part.trim_end())
        .filter(|part| !part.is_empty())
        .collect();
    parts.join("\n")
}

/// The error of a compiler that stopped, having written `output`.
pub fn failed(output: String) -> ToolchainError {
    ToolchainError::Failed { output }
}

/// A name for a file of this process that no other build uses at the same time.
pub fn unique(stem: &str, extension: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{stem}-{}-{next}.{extension}", std::process::id())
}

/// Whether [`replace_file`] of any process, running or killed, may have made the file `name` to
/// replace the file `replaced` beside it.
pub fn is_temporary(name: &str, replaced: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    name.strip_prefix('.')
        .and_then(|name| name.strip_prefix(replaced))
        .and_then(|name| name.strip_prefix('-'))
        .and_then(|name| name.strip_suffix(".tmp"))
        .and_then(|numbers| numbers.split_once('-'))
        .is_some_and(|(process, number)| is_number(process) && is_number(number))
}

/// Writes `bytes` to `path` through a temporary file next to it, so that nothing ever reads a
/// part of them.
///
/// # Errors
///
/// What the file system said.
pub fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map_or_else(Default::default, OsStr::to_string_lossy);
    let temporary: PathBuf = path.with_file_name(unique(&format!(".{name}"), "tmp"));
    fs::write(&temporary, bytes)
        .and_then(|()| fs::rename(&temporary, path))
        .inspect_err(|_| {
            // It may not exist; what matters is the error before.
            fs::remove_file(&temporary).ok();
        })
}
