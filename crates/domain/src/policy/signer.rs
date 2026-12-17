//! Who may change which paths of the site repository (specs/008-commit-signer-verification,
//! research R9).

use std::collections::BTreeSet;
use std::fmt;

use super::{IdentityName, RoleName, RuleId};
use crate::configuration::InvalidValue;

/// A path inside the repository in which `*` matches any characters, including `/`, and every
/// other character matches itself.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathPattern(String);

impl PathPattern {
    /// The most bytes a pattern may have.
    pub const MAX: usize = 4096;

    /// Checks a pattern.
    ///
    /// ```
    /// use domain::policy::PathPattern;
    ///
    /// assert!(PathPattern::parse("content/*").is_ok());
    /// assert!(PathPattern::parse("/content/*").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], and [`InvalidValue::InvalidPattern`]
    /// for a pattern that starts with `/` or contains `\`, which no path in the repository does.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        if text.is_empty() {
            Err(InvalidValue::Empty)
        } else if text.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: text.len(),
            })
        } else if text.starts_with('/') {
            Err(InvalidValue::InvalidPattern {
                reason: "must not start with `/`; paths are relative to the repository",
            })
        } else if text.contains('\\') {
            Err(InvalidValue::InvalidPattern {
                reason: "must not contain `\\`; separate directories with `/`",
            })
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    /// The pattern as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PathPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One entry of a signers file: these roles and admins may change the paths these patterns match.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignerRule {
    source: String,
    index: usize,
    paths: Vec<PathPattern>,
    roles: BTreeSet<RoleName>,
    admins: BTreeSet<IdentityName>,
}

impl SignerRule {
    /// The rule at `index`, counted from 0, of the file `source`, written relative to the site
    /// repository.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a path, and [`InvalidValue::NoSigners`] without a role or
    /// an admin.
    pub fn new(
        source: &str,
        index: usize,
        paths: Vec<PathPattern>,
        roles: BTreeSet<RoleName>,
        admins: BTreeSet<IdentityName>,
    ) -> Result<Self, InvalidValue> {
        if paths.is_empty() {
            Err(InvalidValue::TooFew { min: 1 })
        } else if roles.is_empty() && admins.is_empty() {
            Err(InvalidValue::NoSigners)
        } else {
            Ok(Self {
                source: source.to_owned(),
                index,
                paths,
                roles,
                admins,
            })
        }
    }

    /// The patterns of the paths that may be changed.
    #[must_use]
    pub fn paths(&self) -> &[PathPattern] {
        &self.paths
    }

    /// The roles whose holders may change them.
    #[must_use]
    pub const fn roles(&self) -> &BTreeSet<RoleName> {
        &self.roles
    }

    /// The admins who may change them, whatever their roles.
    #[must_use]
    pub const fn admins(&self) -> &BTreeSet<IdentityName> {
        &self.admins
    }

    /// The file the rule is in.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The rule's identifier, such as `policy/signers.toml#rules[0]`.
    #[must_use]
    pub fn rule(&self) -> RuleId {
        RuleId::new(format!("{}#rules[{}]", self.source, self.index))
    }
}
