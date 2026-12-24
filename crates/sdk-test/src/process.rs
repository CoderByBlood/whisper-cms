//! Running `whisper`.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// What went wrong, and what to do.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// There is no `whisper` to run.
    #[error(
        "`whisper` was not found ({looked}); install WhisperCMS, or set the environment variable \
         `WHISPER` to its path"
    )]
    WhisperNotFound {
        /// Where it was looked for.
        looked: String,
    },
    /// `whisper` did not do what was asked: the build failed, or the tests or the package were
    /// refused.
    #[error("`whisper` ended with {}:\n{output}", status.map_or_else(|| "a signal".to_owned(), |status| format!("the status {status}")))]
    Failed {
        /// Its exit status; `None` when a signal ended it.
        status: Option<i32>,
        /// What it wrote.
        output: String,
    },
    /// What `whisper` reported cannot be read.
    #[error(
        "the report of `whisper` cannot be read: {reason}; use a WhisperCMS of the same version as \
         whispercms-test"
    )]
    Unreadable {
        /// Why.
        reason: String,
    },
    /// A test has an event of a plugin whose values are not the JSON of any.
    #[error("`{text}` is not the JSON of the values of an event: {reason}")]
    NoEvent {
        /// What it has.
        text: String,
        /// Why it is none.
        reason: String,
    },
    /// A test has a proposal that is not the JSON of one.
    #[error("`{text}` is not the JSON of a proposal: {reason}")]
    NoProposal {
        /// What it has.
        text: String,
        /// Why it is none.
        reason: String,
    },
}

/// The `whisper` program that builds and tests plugins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whisper {
    program: PathBuf,
}

impl Whisper {
    /// The variable that names the program.
    pub const VARIABLE: &'static str = "WHISPER";

    /// The program that the environment variable `WHISPER` names, else `whisper` on the `PATH`.
    #[must_use]
    pub fn from_env() -> Self {
        let program = std::env::var_os(Self::VARIABLE).unwrap_or_else(|| OsString::from("whisper"));
        Self::at(program)
    }

    /// The program at `program`.
    #[must_use]
    pub fn at(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// The program.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Runs `whisper args` with `input` on its standard input, and gives its output.
    pub(crate) fn run(&self, args: &[&std::ffi::OsStr], input: &str) -> Result<Output, Error> {
        let not_found = |error: io::Error| Error::WhisperNotFound {
            looked: format!("{}: {error}", self.program.display()),
        };
        let mut child = Command::new(&self.program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(not_found)?;
        // A `whisper` that stops reading early fails on its own; what it says is in its output.
        let _ = child
            .stdin
            .take()
            .map(|mut stdin| stdin.write_all(input.as_bytes()));
        child.wait_with_output().map_err(not_found)
    }
}

/// Everything that `output` wrote, standard error first.
pub(crate) fn written(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    )
}

/// The failure that `output` is.
pub(crate) fn failed(output: &Output) -> Error {
    Error::Failed {
        status: output.status.code(),
        output: written(output),
    }
}
