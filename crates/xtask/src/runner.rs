//! Running external tools (contracts/xtask-lib.md, *Running tools*).

use std::fmt;
use std::io;
use std::path::Path;
use std::process::Command;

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
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { program } => write!(f, "`{program}` was not found on the PATH"),
            Self::Io { program, message } => write!(f, "`{program}` could not be run: {message}"),
        }
    }
}

/// Runs external programs. Consumed through generics (Principle II).
pub trait ToolRunner {
    /// Runs `program` with `args` in `dir`, waits for it, and returns what it printed.
    ///
    /// # Errors
    ///
    /// [`ToolError`] if the program is missing or cannot be started. A program that runs and
    /// fails is not an error: its status is in the [`ToolOutput`].
    fn run(&self, program: &str, args: &[&str], dir: &Path) -> Result<ToolOutput, ToolError>;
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
