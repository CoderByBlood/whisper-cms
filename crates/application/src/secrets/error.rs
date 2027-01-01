//! Why a secrets operation failed.

use std::path::PathBuf;

use domain::configuration::{EnvironmentName, InvalidValue};
use domain::secrets::SecretName;

/// Why a secrets operation failed (data-model.md `SecretsError`). Messages name the environment,
/// the secret, and the cause, and never contain a value or a key.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretsError {
    /// The protection key cannot be found or reached.
    #[error("the protection key is unavailable: {reason}")]
    KeyUnavailable {
        /// Where it was looked for, and why it could not be had.
        reason: String,
    },
    /// The protection key's text is not a key.
    #[error("the protection key in {origin} must be 64 hexadecimal characters")]
    KeyInvalid {
        /// Where the text came from.
        origin: String,
    },
    /// The key file may be read or written by others.
    #[error(
        "the key file {} may be read or written by its group or by others; make it readable by \
         its owner only (chmod 600), or, where it belongs to root, also by its group (chmod 440; \
         defaultMode: 0440 in Kubernetes)",
        path.display()
    )]
    KeyFileExposed {
        /// The key file.
        path: PathBuf,
    },
    /// The key file belongs to another user, who could read and replace the key.
    #[error(
        "the key file {} belongs to user {owner}, but this is user {user}; it must belong to the \
         user that runs this, or to root",
        path.display()
    )]
    KeyFileForeign {
        /// The key file.
        path: PathBuf,
        /// The number of the user it belongs to.
        owner: u32,
        /// The number of the user that runs this.
        user: u32,
    },
    /// The protection key does not open the store.
    #[error("the protection key does not open the secrets store: it is the wrong key")]
    WrongKey,
    /// The store was altered or cannot be decrypted or parsed.
    #[error("the secrets store {} is altered or damaged: {reason}", path.display())]
    Damaged {
        /// The store.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },
    /// The store's format version is newer than this release reads.
    #[error(
        "the secrets store has format version {version}, which needs a newer release of \
         WhisperCMS; this release reads versions 1 and 2"
    )]
    UnsupportedVersion {
        /// The version found.
        version: u16,
    },
    /// The secret is not stored.
    #[error("no secret `{name}` is stored for environment `{environment}`")]
    Missing {
        /// The environment.
        environment: EnvironmentName,
        /// The secret.
        name: SecretName,
    },
    /// Only the server writes this secret.
    #[error(
        "`{name}` is written by the server itself; `whisper secret remove` makes it begin anew"
    )]
    Reserved {
        /// The secret.
        name: SecretName,
    },
    /// The value cannot be what the secret is for.
    #[error("the value of `{name}` {reason}")]
    Unfit {
        /// The secret.
        name: SecretName,
        /// The rule that it breaks.
        reason: InvalidValue,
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
    /// No repository exists yet to define the site's environments, and the name given is not a
    /// valid environment name (spec FR-016b).
    #[error("`{environment}` is not a valid environment name")]
    InvalidEnvironment {
        /// The environment named.
        environment: String,
        /// Why it is invalid.
        #[source]
        reason: InvalidValue,
    },
    /// The store holds as many secrets as it may.
    #[error("the secrets store already holds {max} secrets, the most it may")]
    Full {
        /// The most secrets a store may hold.
        max: usize,
    },
    /// A re-key needs a new key the operator supplies.
    #[error(
        "the protection key comes from a key file or WHISPER_SECRETS_KEY, so the new key must too; \
         create one with `whisper secret new-key` and give it with --new-key-file"
    )]
    KeyNotReplaceable,
    /// The store cannot be read or written.
    #[error("the secrets store {} cannot be read or written: {reason}", path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// Why.
        reason: String,
    },
}

impl SecretsError {
    /// The error's kind, as the `outcome` label of `whisper.secrets.operations`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::KeyUnavailable { .. } => "key_unavailable",
            Self::KeyInvalid { .. } => "key_invalid",
            Self::KeyFileExposed { .. } => "key_file_exposed",
            Self::KeyFileForeign { .. } => "key_file_foreign",
            Self::WrongKey => "wrong_key",
            Self::Damaged { .. } => "damaged",
            Self::UnsupportedVersion { .. } => "unsupported_version",
            Self::Missing { .. } => "missing",
            Self::Reserved { .. } => "reserved",
            Self::Unfit { .. } => "unfit",
            Self::UnknownEnvironment { .. } => "unknown_environment",
            Self::InvalidEnvironment { .. } => "invalid_environment",
            Self::Full { .. } => "full",
            Self::KeyNotReplaceable => "key_not_replaceable",
            Self::Io { .. } => "io",
        }
    }
}

/// Formats environment names as `` `a`, `b` ``.
fn list(names: &[EnvironmentName]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}
