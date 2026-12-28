//! Notices: a message by which the host of a repository says that something was pushed to it
//! (specs/039-live-content-updates research R12). Nothing in it matters but who sent it.

use std::collections::BTreeSet;
use std::fmt;

use crate::REDACTED;
use crate::configuration::InvalidValue;
use crate::endpoint::HeaderName;
use crate::proof::{Form, ProofKey, ProofKind};
use crate::secrets::SecretValue;

/// Who sends notices, which says how they are signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoticeSender {
    /// GitHub, and others that sign as it does.
    Github,
    /// GitLab, with a signing token or with its older secret token.
    Gitlab,
    /// Forgejo.
    Forgejo,
}

impl NoticeSender {
    /// Every sender there is.
    pub const ALL: [Self; 3] = [Self::Github, Self::Gitlab, Self::Forgejo];

    /// The name in the settings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Gitlab => "gitlab",
            Self::Forgejo => "forgejo",
        }
    }

    /// The sender that the settings name `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }
}

impl fmt::Display for NoticeSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a signing token of GitLab begins.
const SIGNING_TOKEN: &str = "whsec_";

/// The secret that the site shares with the sender of its notices, which nobody guesses.
pub struct NoticeSecret(SecretValue);

impl NoticeSecret {
    /// The fewest characters.
    pub const MIN: usize = 32;

    /// The fewest different characters.
    pub const MIN_DIFFERENT: usize = 10;

    /// Checks a secret.
    ///
    /// ```
    /// use domain::notice::NoticeSecret;
    /// use domain::secrets::SecretValue;
    ///
    /// let secret = |text: &str| SecretValue::new(text.into()).and_then(NoticeSecret::new);
    /// assert!(secret("0123456789abcdef0123456789abcdef").is_ok());
    /// assert!(secret("my-secret-token").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for one that is too short or too simple, that has other than visible ASCII
    /// characters, or that begins with `whsec_` and is no signing token. The error does not have the secret.
    pub fn new(secret: SecretValue) -> Result<Self, InvalidValue> {
        Self::check(&secret).map(|()| Self(secret))
    }

    /// Checks a secret that somebody else keeps.
    ///
    /// # Errors
    ///
    /// Those of [`Self::new`].
    pub fn check(secret: &SecretValue) -> Result<(), InvalidValue> {
        let bytes = secret.expose();
        let different: BTreeSet<&u8> = bytes.iter().collect();
        let refused = |reason| Err(InvalidValue::Malformed { reason });
        if !bytes.iter().all(u8::is_ascii_graphic) {
            refused("must be visible ASCII characters without spaces, without a line end")
        } else if bytes.len() < Self::MIN {
            refused("must have at least 32 characters")
        } else if different.len() < Self::MIN_DIFFERENT {
            refused("must have at least 10 different characters")
        } else if bytes.starts_with(SIGNING_TOKEN.as_bytes()) {
            let form = ProofKind::Signature(Form::StandardWebhooks);
            ProofKey::new(&form, secret).map(|_| ())
        } else {
            Ok(())
        }
    }

    /// What checks the notices that `sender` sends.
    ///
    /// # Errors
    ///
    /// None for a secret that was checked.
    pub fn key(&self, sender: NoticeSender) -> Result<ProofKey, InvalidValue> {
        let signs = self.0.expose().starts_with(SIGNING_TOKEN.as_bytes());
        let kind = match sender {
            NoticeSender::Github => Ok(ProofKind::Signature(Form::Github)),
            NoticeSender::Forgejo => Ok(ProofKind::Signature(Form::Forgejo)),
            NoticeSender::Gitlab if signs => Ok(ProofKind::Signature(Form::StandardWebhooks)),
            NoticeSender::Gitlab => HeaderName::new("x-gitlab-token").map(ProofKind::Token),
        };
        kind.and_then(|kind| ProofKey::new(&kind, &self.0))
    }
}

impl fmt::Debug for NoticeSecret {
    /// Writes `[redacted]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED)
    }
}
