//! The proof that an endpoint needs, as its manifest declares it.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::endpoint::HeaderName;
use crate::endpoint::name::hyphened;

/// What a plugin calls one of its secrets, such as `signing`. It is written as the name of an endpoint
/// is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretLabel(String);

impl SecretLabel {
    /// The most bytes of a name.
    pub const MAX: usize = 32;

    /// Checks a name.
    ///
    /// ```
    /// use domain::proof::SecretLabel;
    ///
    /// assert!(SecretLabel::new("signing").is_ok());
    /// assert!(SecretLabel::new("signing.key").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] and [`InvalidValue::Malformed`].
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        hyphened(text, Self::MAX).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SecretLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How a service signs its messages. Every form is HMAC-SHA256.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    /// GitHub: `X-Hub-Signature-256`.
    Github,
    /// Forgejo: `X-Forgejo-Signature`.
    Forgejo,
    /// Stripe: `Stripe-Signature`, with a time.
    Stripe,
    /// Shopify: `X-Shopify-Hmac-Sha256`, or `Shopify-Hmac-Sha256`.
    Shopify,
    /// Slack: `X-Slack-Signature` and `X-Slack-Request-Timestamp`.
    Slack,
    /// Standard Webhooks, which many services use: `webhook-signature`, `webhook-id`, and
    /// `webhook-timestamp`.
    StandardWebhooks,
}

impl Form {
    /// Every form there is.
    pub const ALL: [Self; 6] = [
        Self::Github,
        Self::Forgejo,
        Self::Stripe,
        Self::Shopify,
        Self::Slack,
        Self::StandardWebhooks,
    ];

    /// The name in manifests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Forgejo => "forgejo",
            Self::Stripe => "stripe",
            Self::Shopify => "shopify",
            Self::Slack => "slack",
            Self::StandardWebhooks => "standard-webhooks",
        }
    }

    /// The form that a manifest names `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }
}

impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What proves who sent a message.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProofKind {
    /// A signature of the message, in this form.
    Signature(Form),
    /// The secret itself, in this header; in `Authorization` after `Bearer `.
    Token(HeaderName),
}

/// The proof that an endpoint needs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProofNeed {
    /// What proves it.
    pub by: ProofKind,
    /// The secret that it is checked with.
    pub secret: SecretLabel,
}

impl fmt::Display for ProofNeed {
    /// The proof as a manifest writes it: `{ signature = "stripe", secret = "signing" }`. None of its
    /// names needs an escape.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (key, value) = match &self.by {
            ProofKind::Signature(form) => ("signature", form.as_str()),
            ProofKind::Token(header) => ("token", header.as_str()),
        };
        write!(f, "{{ {key} = \"{value}\", secret = \"{}\" }}", self.secret)
    }
}
