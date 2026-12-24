//! Why a certificate cannot be used or obtained. No message has a key or an account in it.

use std::path::PathBuf;

use domain::certificate::KeptError;
use jiff::Timestamp;

use crate::secrets::SecretsError;

/// Why a certificate cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CertificateError {
    /// Its text is no certificate, or no key.
    #[error("the certificate cannot be read: {reason}")]
    Unreadable {
        /// What is wrong.
        reason: String,
    },
    /// The key is another certificate's.
    #[error("the key does not belong to the certificate")]
    KeyDoesNotFit,
    /// It is not for a host name of the site.
    #[error("the certificate is not for `{host}`")]
    NotCovered {
        /// The first name it is not for.
        host: String,
    },
    /// It begins later.
    #[error("the certificate is valid from {from} on, and this machine's clock says {now}")]
    NotYetValid {
        /// When it begins.
        from: Timestamp,
        /// The time now.
        now: Timestamp,
    },
    /// It has run out.
    #[error("the certificate ended at {at}, and this machine's clock says {now}")]
    Ended {
        /// When it ended.
        at: Timestamp,
        /// The time now.
        now: Timestamp,
    },
    /// A file cannot be read.
    #[error("{} cannot be read: {reason}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        reason: String,
    },
    /// Others may read the key.
    #[error(
        "the key file {} may be read or written by its group or by others; make it readable by \
         its owner only (chmod 600)",
        path.display()
    )]
    KeyFileExposed {
        /// The file.
        path: PathBuf,
    },
    /// A file is larger than any certificate or key in use.
    #[error("{} is too large for a certificate or key", path.display())]
    TooLarge {
        /// The file.
        path: PathBuf,
    },
}

impl CertificateError {
    /// A short name that does not change.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Unreadable { .. } => "unreadable",
            Self::KeyDoesNotFit => "key_does_not_fit",
            Self::NotCovered { .. } => "not_covered",
            Self::NotYetValid { .. } => "not_yet_valid",
            Self::Ended { .. } => "ended",
            Self::Io { .. } => "io",
            Self::KeyFileExposed { .. } => "key_file_exposed",
            Self::TooLarge { .. } => "too_large",
        }
    }

    /// The short name under which a server says that it does not start for this, which does not
    /// change.
    #[must_use]
    pub const fn refusal(&self) -> &'static str {
        match self {
            Self::Unreadable { .. } | Self::Io { .. } | Self::TooLarge { .. } => {
                "certificate_unreadable"
            }
            Self::KeyDoesNotFit => "certificate_key",
            Self::NotCovered { .. } => "certificate_names",
            Self::NotYetValid { .. } | Self::Ended { .. } => "certificate_time",
            Self::KeyFileExposed { .. } => "key_file_exposed",
        }
    }
}

/// Why an authority gave no certificate.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthorityError {
    /// It cannot be reached.
    #[error("the certificate authority cannot be reached: {reason}")]
    Unreachable {
        /// Why.
        reason: String,
    },
    /// The proxy through which it is reached does not lead there.
    #[error("the proxy does not lead to the certificate authority: {reason}")]
    Proxy {
        /// Why.
        reason: String,
    },
    /// It did not answer in time.
    #[error("the certificate authority did not answer in time")]
    TimedOut,
    /// It refused.
    #[error("the certificate authority refused: {reason}")]
    Refused {
        /// What it says.
        reason: String,
        /// When it may be asked again, if it says.
        not_before: Option<Timestamp>,
    },
    /// It does not know the account. The next attempt makes a new one.
    #[error("the certificate authority does not know this server's account any more")]
    UnknownAccount,
    /// It could not see that a host name leads to this server.
    #[error(
        "the certificate authority could not see that `{host}` leads to this server: {reason}. Its \
         DNS entry must name this machine, and the ports 443 and 80 must be reachable from the \
         internet"
    )]
    Unproved {
        /// The host name.
        host: String,
        /// What the authority says.
        reason: String,
    },
    /// It offers no way of proving a host name that this server has.
    #[error("the certificate authority offers no way of proving `{host}` that this server has")]
    NoWay {
        /// The host name.
        host: String,
    },
    /// It gave something that cannot be used.
    #[error("the certificate authority's answer cannot be used: {reason}")]
    Invalid {
        /// What is wrong.
        reason: String,
    },
}

impl AuthorityError {
    /// The error's kind, as the `outcome` label of `whisper.certificate.attempts`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Unreachable { .. } => "unreachable",
            Self::Proxy { .. } => "proxy",
            Self::TimedOut => "timed_out",
            Self::Refused { .. } => "refused",
            Self::UnknownAccount => "unknown_account",
            Self::Unproved { .. } => "unproved",
            Self::NoWay { .. } => "no_way",
            Self::Invalid { .. } => "invalid",
        }
    }

    /// When the authority may be asked again, if it says.
    #[must_use]
    pub const fn not_before(&self) -> Option<Timestamp> {
        match self {
            Self::Refused { not_before, .. } => *not_before,
            _ => None,
        }
    }
}

/// Why a server cannot keep certificates by itself. It does not start then, as it would ask the
/// authority again at every start.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The secrets store, where they are kept.
    #[error("automatic certificates are kept in the secrets store: {0}")]
    Secrets(#[from] SecretsError),
    /// What is kept there.
    #[error("what is stored of the automatic certificate cannot be used: {0}")]
    Kept(#[from] KeptError),
}
