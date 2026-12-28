//! Why a repository operation failed.

use std::path::PathBuf;
use std::time::Duration;

use domain::configuration::{BranchName, EnvironmentName, InvalidValue};
use domain::repository::{CommitId, EntryKind};

use crate::secrets::SecretsError;

/// Why a repository operation failed (data-model.md `GitError`). Messages name the repository,
/// environment, branch, or path concerned, and never contain a credential.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    /// There is no repository in the site directory.
    #[error(
        "there is no repository at {}; run `whisper pull` to clone it, or `whisper init` to \
         create a site",
        path.display()
    )]
    NoRepository {
        /// Where it was looked for.
        path: PathBuf,
    },
    /// There is nothing to clone or pull from.
    #[error(
        "the instance settings name no `repository` to clone or pull from; set `repository` to \
         an `https://` address or a local path"
    )]
    NoSource,
    /// The remote is an SSH address, which this release does not support.
    #[error(
        "`{address}` is an SSH address, which is not supported yet (TD-17); use its `https://` \
         address and store a token as `git.remote.token` with `whisper secret set`"
    )]
    UnsupportedRemote {
        /// The address.
        address: String,
    },
    /// The instance settings name no trusted commit, so nothing says where trust starts.
    #[error(
        "`trusted_commit` is not set; name the commit this instance trusts in the instance \
         settings"
    )]
    NoTrustedCommit,
    /// The trusted commit is not in the history fetched.
    #[error(
        "the remote does not contain the trusted commit {} on its branches; check \
         `trusted_commit` in the instance settings",
        commit.short()
    )]
    TrustedCommitMissing {
        /// The trusted commit.
        commit: CommitId,
    },
    /// The clone destination exists and is not an empty directory.
    #[error(
        "{} exists and is not an empty directory or a repository; nothing was changed",
        path.display()
    )]
    DestinationNotEmpty {
        /// The destination.
        path: PathBuf,
    },
    /// The remote cannot be reached.
    #[error("cannot reach the repository at {address}: {reason}")]
    Unreachable {
        /// The remote's address or path.
        address: String,
        /// Why.
        reason: String,
    },
    /// The remote took longer than it may to send what was asked for.
    #[error("the remote {address} did not send everything within {} seconds", limit.as_secs_f32())]
    TooSlow {
        /// The remote's address.
        address: String,
        /// How long it may take.
        limit: Duration,
    },
    /// The remote refused the credentials, or asked for some when none is stored.
    #[error("{}", refused(address, *token_stored))]
    CredentialsRefused {
        /// The remote's address.
        address: String,
        /// Whether a token was stored and sent.
        token_stored: bool,
    },
    /// The token could not be read from the secrets store.
    #[error("cannot read the token for the remote: {0}")]
    Credentials(SecretsError),
    /// A token is needed and no environment was chosen for it.
    #[error(
        "the remote needs a token, and {}; choose the environment whose `git.remote.token` to \
         use with --environment",
        defined_text(defined)
    )]
    EnvironmentRequired {
        /// The site's environments, in name order; empty before the site is cloned.
        defined: Vec<EnvironmentName>,
    },
    /// Tracked files were changed outside Git, and a pull would overwrite them.
    #[error(
        "the working copy has changes a pull would overwrite: {}; restore them with `git \
         restore`, or commit them to the site repository",
        paths.join(", ")
    )]
    WorkingCopyChanged {
        /// The changed files.
        paths: Vec<String>,
    },
    /// The repository cannot be read.
    #[error("the repository is damaged: {reason}; run `whisper integrity` for details")]
    Damaged {
        /// What is wrong.
        reason: String,
    },
    /// The site configuration does not define the environment.
    #[error(
        "the site has no environment `{environment}`; its environments are {}",
        list(defined)
    )]
    UnknownEnvironment {
        /// The environment named.
        environment: String,
        /// The site's environments, in name order.
        defined: Vec<EnvironmentName>,
    },
    /// The environment's branch does not exist.
    #[error("branch `{branch}` of environment `{environment}` does not exist; run `whisper pull`")]
    MissingBranch {
        /// The environment.
        environment: EnvironmentName,
        /// Its branch.
        branch: BranchName,
    },
    /// No such path in the environment's head commit.
    #[error("environment `{environment}` has no `{path}`")]
    NotFound {
        /// The environment.
        environment: EnvironmentName,
        /// The path.
        path: String,
    },
    /// The path is not a file; links are never read.
    #[error("`{path}` in environment `{environment}` is a {kind}, not a file")]
    NotAFile {
        /// The environment.
        environment: EnvironmentName,
        /// The path.
        path: String,
        /// What it is.
        kind: EntryKind,
    },
    /// The path is not a directory.
    #[error("`{path}` in environment `{environment}` is a {kind}, not a directory")]
    NotADirectory {
        /// The environment.
        environment: EnvironmentName,
        /// The path.
        path: String,
        /// What it is.
        kind: EntryKind,
    },
    /// The file is larger than reads allow.
    #[error(
        "`{path}` in environment `{environment}` is {size} bytes, more than the {limit}-byte \
         limit for reads"
    )]
    TooLarge {
        /// The environment.
        environment: EnvironmentName,
        /// The path.
        path: String,
        /// Its size.
        size: u64,
        /// The limit.
        limit: u64,
    },
    /// The path is not a plain relative path inside the repository.
    #[error("`{path}` cannot be read from environment `{environment}`: it {reason}")]
    RefusedPath {
        /// The environment.
        environment: EnvironmentName,
        /// The path, as given.
        path: String,
        /// The rule it breaks.
        reason: InvalidValue,
    },
    /// A trusted root certificate cannot be read, or is not a PEM certificate.
    #[error("the trusted certificate cannot be used: {reason}")]
    InvalidCertificate {
        /// Why.
        reason: String,
    },
    /// A file in the repository or its working copy cannot be read or written.
    #[error("{} cannot be read or written: {reason}", path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// Why.
        reason: String,
    },
}

impl GitError {
    /// The error's kind, as the `outcome` label of `whisper.git.operations`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NoRepository { .. } => "no_repository",
            Self::NoSource => "no_source",
            Self::UnsupportedRemote { .. } => "unsupported_remote",
            Self::NoTrustedCommit => "no_trusted_commit",
            Self::TrustedCommitMissing { .. } => "trusted_commit_missing",
            Self::DestinationNotEmpty { .. } => "destination_not_empty",
            Self::Unreachable { .. } => "unreachable",
            Self::TooSlow { .. } => "too_slow",
            Self::CredentialsRefused { .. } => "credentials_refused",
            Self::Credentials(_) => "credentials",
            Self::EnvironmentRequired { .. } => "environment_required",
            Self::WorkingCopyChanged { .. } => "working_copy_changed",
            Self::Damaged { .. } => "damaged",
            Self::UnknownEnvironment { .. } => "unknown_environment",
            Self::MissingBranch { .. } => "missing_branch",
            Self::NotFound { .. } => "not_found",
            Self::NotAFile { .. } => "not_a_file",
            Self::NotADirectory { .. } => "not_a_directory",
            Self::TooLarge { .. } => "too_large",
            Self::RefusedPath { .. } => "refused_path",
            Self::InvalidCertificate { .. } => "invalid_certificate",
            Self::Io { .. } => "io",
        }
    }
}

impl GitError {
    /// Whether it can work later without another commit: the reason is not in what the commit holds.
    #[must_use]
    pub const fn is_passing(&self) -> bool {
        !matches!(
            self,
            Self::EnvironmentRequired { .. }
                | Self::UnknownEnvironment { .. }
                | Self::NotFound { .. }
                | Self::NotAFile { .. }
                | Self::NotADirectory { .. }
                | Self::TooLarge { .. }
                | Self::RefusedPath { .. }
        )
    }
}

/// Why reading a commit's tree failed, before the environment is known: the read use cases turn
/// it into a [`GitError`] that names the environment and the path.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TreeReadError {
    /// No such path.
    #[error("no such path")]
    NotFound,
    /// The path is not a file.
    #[error("a {0}, not a file")]
    NotAFile(EntryKind),
    /// The path is not a directory.
    #[error("a {0}, not a directory")]
    NotADirectory(EntryKind),
    /// The file is larger than the limit.
    #[error("{size} bytes, more than the limit")]
    TooLarge {
        /// Its size.
        size: u64,
    },
    /// The repository could not be read.
    #[error(transparent)]
    Git(#[from] GitError),
}

/// The message for refused credentials.
fn refused(address: &str, token_stored: bool) -> String {
    if token_stored {
        format!(
            "the repository at {address} refused the stored token; replace it with `whisper \
             secret set git.remote.token`"
        )
    } else {
        format!(
            "the repository at {address} needs a token, and no `git.remote.token` is stored for \
             the environment; store one with `whisper secret set git.remote.token`"
        )
    }
}

/// The sentence ending for [`GitError::EnvironmentRequired`].
fn defined_text(defined: &[EnvironmentName]) -> String {
    if defined.is_empty() {
        "the site's environments are not known before it is cloned".to_owned()
    } else {
        format!("the site has several environments ({})", list(defined))
    }
}

/// Formats environment names as `` `a`, `b` ``.
fn list(names: &[EnvironmentName]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}
