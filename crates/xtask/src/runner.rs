//! Running external tools (contracts/xtask-lib.md, *Running tools*).

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// What a finished program returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolOutput {
    /// The exit status; `-1` if the program was ended by a signal.
    pub status: i32,
    /// Standard output, decoded lossily as UTF-8.
    pub stdout: String,
    /// Standard error, decoded lossily as UTF-8.
    pub stderr: String,
}

impl ToolOutput {
    /// True if the program exited with status 0.
    #[must_use]
    pub const fn success(&self) -> bool {
        self.status == 0
    }

    /// Standard output followed by standard error, trimmed.
    #[must_use]
    pub fn combined(&self) -> String {
        format!("{}{}", self.stdout, self.stderr).trim().to_owned()
    }
}

/// Why a program could not be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolError {
    /// The program is not installed or not on the `PATH`.
    NotFound {
        /// The program that was looked for.
        program: String,
    },
    /// The program exists but could not be started.
    Io {
        /// The program that failed to start.
        program: String,
        /// The operating system's explanation.
        message: String,
    },
    /// The program took too long and was stopped.
    Stopped {
        /// The program that was stopped.
        program: String,
        /// How long it could take.
        limit: Duration,
    },
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { program } => write!(f, "`{program}` was not found on the PATH"),
            Self::Io { program, message } => write!(f, "`{program}` could not be run: {message}"),
            Self::Stopped { program, limit } => {
                write!(
                    f,
                    "`{program}` was stopped after {} seconds",
                    limit.as_secs()
                )
            }
        }
    }
}

/// Runs external programs, also several at a time. Consumed through generics (Principle II).
pub trait ToolRunner: Sync {
    /// Runs `program` with `args` in `dir`, waits for it, and returns what it printed.
    ///
    /// # Errors
    ///
    /// [`ToolError`] if the program is missing or cannot be started. A program that runs and
    /// fails is not an error: its status is in the [`ToolOutput`].
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError>;

    /// [`run`](Self::run), but a program that takes longer than `limit` is stopped, and what it printed stays
    /// in `stdout.txt` and `stderr.txt` in `dir`. Runners that start no program need not provide it.
    ///
    /// # Errors
    ///
    /// As [`run`](Self::run), and [`ToolError::Stopped`].
    fn run_within(
        &self,
        program: &str,
        args: &[&str],
        dir: &Path,
        _limit: Duration,
    ) -> Result<ToolOutput, ToolError> {
        self.run(program, args, dir)
    }
}

/// The real runner, using operating-system processes.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessRunner;

impl ToolRunner for ProcessRunner {
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError> {
        Command::new(program)
            .args(args)
            .current_dir(dir)
            .output()
            .map(|output| ToolOutput {
                status: output.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
            .map_err(|error| tool_error(program, &error, dir))
    }

    fn run_within(
        &self,
        program: &str,
        args: &[&str],
        dir: &Path,
        limit: Duration,
    ) -> Result<ToolOutput, ToolError> {
        // Files take whatever is written, however much, and do not wait for programs that this one started.
        let [stdout, stderr] = ["stdout.txt", "stderr.txt"].map(|name| dir.join(name));
        let read = |path: &Path| {
            let bytes = fs::read(path).unwrap_or_default();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        File::create(&stdout)
            .and_then(|out| File::create(&stderr).map(|err| (out, err)))
            .and_then(|(out, err)| {
                Command::new(program)
                    .args(args)
                    .current_dir(dir)
                    .stdin(Stdio::null())
                    .stdout(out)
                    .stderr(err)
                    .spawn()
            })
            .and_then(|child| ended_within(child, limit))
            .map_err(|error| tool_error(program, &error, dir))
            .and_then(|ended| {
                let status = ended.ok_or_else(|| ToolError::Stopped {
                    program: program.to_owned(),
                    limit,
                });
                status.map(|status| ToolOutput {
                    status: status.code().unwrap_or(-1),
                    stdout: read(&stdout),
                    stderr: read(&stderr),
                })
            })
    }
}

/// Waits for `child` to end, or stops it when it takes longer than `limit`: then it has no status.
fn ended_within(mut child: Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(None) if started.elapsed() < limit => thread::sleep(Duration::from_millis(20)),
            Ok(None) => return child.kill().and_then(|()| child.wait()).map(|_| None),
            ended => return ended,
        }
    }
}

fn tool_error(program: &str, error: &io::Error, dir: &Path) -> ToolError {
    // A missing working directory also reports `NotFound`; only blame the program when the
    // directory is usable.
    if error.kind() == io::ErrorKind::NotFound && dir.is_dir() {
        ToolError::NotFound {
            program: program.to_owned(),
        }
    } else {
        ToolError::Io {
            program: program.to_owned(),
            message: error.to_string(),
        }
    }
}
