//! The name of a secret.

use std::fmt;

use crate::configuration::InvalidValue;
use crate::policy::{ExtensionId, IdentityName};
use crate::proof::SecretLabel;

/// The name of a secret, such as `git.remote.token`: 1–128 characters, a lowercase ASCII letter
/// first, then lowercase letters, digits, `.`, `-`, or `_` (FR-003). Names are not secret and may
/// be shown and logged.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretName(String);

impl SecretName {
    /// The most characters a name may have.
    pub const MAX: usize = 128;

    /// Checks a secret name.
    ///
    /// ```
    /// use domain::secrets::SecretName;
    ///
    /// assert!(SecretName::new("git.remote.token").is_ok());
    /// assert!(SecretName::new("Git").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::Malformed`]; none of
    /// them contains the text.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        Self::checked(value.into())
    }

    /// The name of the password for the proxy that the server reaches others through.
    #[must_use]
    pub fn proxy_password() -> Self {
        Self("outbound.proxy.password".to_owned())
    }

    /// The checks of [`SecretName::new`], kept out of the generic function.
    fn checked(value: String) -> Result<Self, InvalidValue> {
        let length = value.chars().count();
        let well_formed = value.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && value.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_')
            });
        if length == 0 {
            Err(InvalidValue::Empty)
        } else if length > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: length,
            })
        } else if well_formed {
            Ok(Self(value))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must start with a lowercase letter and contain only lowercase letters, \
                         digits, `.`, `-`, and `_`",
            })
        }
    }

    /// `git.remote.token`: the token for the site's Git remote, which only the Git remote's
    /// trusted reader reads (specs/007-git-repository-access, FR-016b).
    #[must_use]
    pub fn git_remote_token() -> Self {
        Self("git.remote.token".to_owned())
    }

    /// `tls.automatic`: the certificate that the server obtains by itself, with its key and its
    /// account, which only the server writes and reads (specs/019-ingress-controller research R20).
    #[must_use]
    pub fn automatic_certificate() -> Self {
        Self("tls.automatic".to_owned())
    }

    /// `repository.notice`: the secret that the site shares with the host of its repository, which proves its
    /// notices with it (specs/039-live-content-updates research R12).
    #[must_use]
    pub fn notice() -> Self {
        Self("repository.notice".to_owned())
    }

    /// The name of the secret that the plugin `id` calls `label`: `plugin.`, the publisher, the name,
    /// and the label, with a `.` between them. In publisher and name, `.` is written `_.` and `_` is
    /// written `__`, so no two plugins share a secret (specs/027-plugin-endpoints research R10).
    ///
    /// ```
    /// use domain::policy::ExtensionId;
    /// use domain::proof::SecretLabel;
    /// use domain::secrets::SecretName;
    ///
    /// let name = SecretName::of_plugin(&ExtensionId::parse("acme/shop")?, &SecretLabel::new("signing")?)?;
    /// assert_eq!(name.as_str(), "plugin.acme.shop.signing");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] for more than [`Self::MAX`] characters.
    pub fn of_plugin(id: &ExtensionId, label: &SecretLabel) -> Result<Self, InvalidValue> {
        let escaped = |part: &IdentityName| part.as_str().replace('_', "__").replace('.', "_.");
        let (publisher, name) = (escaped(id.publisher()), escaped(id.name()));
        Self::checked(format!("plugin.{publisher}.{name}.{label}"))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SecretName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
