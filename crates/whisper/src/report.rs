//! Exit statuses and the operator-facing error report (data-model.md *Exit status*, *Error
//! report*; docs/contributing/observability.md).

use std::error::Error;

/// The documented exit statuses. A number never changes meaning once released (FR-004).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitStatus {
    /// The command succeeded.
    Success,
    /// An internal or unclassified error.
    Failure,
    /// Invalid options, arguments, or settings values.
    Usage,
    /// Invalid input data (`EX_DATAERR`).
    InvalidInput,
    /// An input does not exist (`EX_NOINPUT`): no site repository to check.
    NoInput,
    /// An external resource is unavailable (`EX_UNAVAILABLE`).
    Unavailable,
    /// Invalid configuration (`EX_CONFIG`).
    InvalidConfiguration,
    /// A file or directory could not be created (`EX_CANTCREAT`).
    CannotCreate,
    /// Permission denied (`EX_NOPERM`): the protection key does not open the secrets store.
    NoPermission,
    /// Try again later (`EX_TEMPFAIL`): another process holds the content index.
    TemporaryFailure,
}

/// The `outcome` label of each status, for `whisper.command.duration`.
const OUTCOMES: [(ExitStatus, &str); 10] = [
    (ExitStatus::Success, "success"),
    (ExitStatus::Failure, "failure"),
    (ExitStatus::Usage, "usage"),
    (ExitStatus::InvalidInput, "invalid_input"),
    (ExitStatus::NoInput, "no_input"),
    (ExitStatus::Unavailable, "unavailable"),
    (ExitStatus::InvalidConfiguration, "invalid_configuration"),
    (ExitStatus::CannotCreate, "cannot_create"),
    (ExitStatus::NoPermission, "no_permission"),
    (ExitStatus::TemporaryFailure, "temporary_failure"),
];

impl ExitStatus {
    /// The status as a metric label value.
    pub fn outcome(self) -> &'static str {
        OUTCOMES
            .iter()
            .find(|(status, _)| *status == self)
            .map_or("failure", |(_, outcome)| outcome)
    }

    /// The number the process exits with.
    pub const fn code(self) -> u8 {
        match self {
            Self::Success => 0,
            Self::Failure => 1,
            Self::Usage => 2,
            Self::InvalidInput => 65,
            Self::NoInput => 66,
            Self::Unavailable => 69,
            Self::InvalidConfiguration => 78,
            Self::CannotCreate => 73,
            Self::TemporaryFailure => 75,
            Self::NoPermission => 77,
        }
    }
}

/// The report for `error`: one `error:` line, then one `caused by:` line per source, outermost
/// first. Continuation lines of a multi-line message are indented by two spaces.
pub fn render(error: &impl Error) -> String {
    let causes = std::iter::successors(error.source(), |e| Error::source(*e))
        .map(|cause| format!("caused by: {}\n", indent(&cause.to_string())));
    std::iter::once(format!("error: {}\n", indent(&error.to_string())))
        .chain(causes)
        .collect()
}

/// `text` with every line after the first indented by two spaces.
fn indent(text: &str) -> String {
    text.replace('\n', "\n  ")
}
