//! Identities and names (data-model.md `IdentityKind` to `RoleName`).

use std::fmt;

use crate::configuration::InvalidValue;

/// The three kinds of identity every privileged action is attributed to (Principle IX.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IdentityKind {
    /// A person who administers or authors the site.
    Admin,
    /// A part of WhisperCMS itself, such as the server.
    System,
    /// An installed extension.
    Extension,
}

impl IdentityKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Admin, Self::System, Self::Extension];

    /// The kind as written in identifiers: `admin`, `system`, or `extension`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::System => "system",
            Self::Extension => "extension",
        }
    }
}

impl fmt::Display for IdentityKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Checks the identifier rule shared by identity and role names: 1–64 characters, lowercase
/// ASCII letters, digits, `-`, `_`, and `.`, starting with a letter or digit.
fn identifier(value: String) -> Result<String, InvalidValue> {
    let length = value.chars().count();
    let well_formed = value
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'));
    if length == 0 {
        Err(InvalidValue::Empty)
    } else if length > IdentityName::MAX {
        Err(InvalidValue::TooLong {
            max: IdentityName::MAX,
            found: length,
        })
    } else if well_formed {
        Ok(value)
    } else {
        Err(InvalidValue::Malformed {
            reason: "must start with a lowercase letter or digit and contain only lowercase \
                     letters, digits, `-`, `_`, and `.`",
        })
    }
}

/// The name of an admin or system identity, such as `ana`: 1–64 characters, lowercase ASCII
/// letters, digits, `-`, `_`, and `.`, starting with a letter or digit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdentityName(String);

impl IdentityName {
    /// The most characters a name may have.
    pub const MAX: usize = 64;

    /// Checks a name.
    ///
    /// ```
    /// # use domain::policy::IdentityName;
    /// assert_eq!(IdentityName::new("ana").map(|n| n.to_string()), Ok("ana".to_owned()));
    /// assert!(IdentityName::new("Ana").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], or [`InvalidValue::Malformed`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        identifier(value.into()).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IdentityName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a role, such as `editor`; the same rule as [`IdentityName`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoleName(String);

impl RoleName {
    /// Checks a role name.
    ///
    /// # Errors
    ///
    /// As [`IdentityName::new`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        identifier(value.into()).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RoleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An extension's identifier, `publisher/name`, each part an [`IdentityName`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtensionId {
    publisher: IdentityName,
    name: IdentityName,
}

impl ExtensionId {
    /// Parses `publisher/name`.
    ///
    /// ```
    /// # use domain::policy::ExtensionId;
    /// assert_eq!(ExtensionId::parse("acme/seo").map(|e| e.to_string()), Ok("acme/seo".to_owned()));
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] without exactly one `/`, or the error of either part.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        match value.split_once('/') {
            Some((publisher, name)) if !name.contains('/') => Ok(Self {
                publisher: IdentityName::new(publisher)?,
                name: IdentityName::new(name)?,
            }),
            _ => Err(InvalidValue::Malformed {
                reason: "must be `publisher/name`",
            }),
        }
    }

    /// The publisher.
    #[must_use]
    pub const fn publisher(&self) -> &IdentityName {
        &self.publisher
    }

    /// The extension's name within its publisher.
    #[must_use]
    pub const fn name(&self) -> &IdentityName {
        &self.name
    }
}

impl fmt::Display for ExtensionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.publisher, self.name)
    }
}

/// The system identities. Later features add more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SystemIdentity {
    /// The server, which records and applies change proposals.
    Server,
}

impl SystemIdentity {
    /// Every system identity.
    pub const ALL: [Self; 1] = [Self::Server];

    /// The identity's name: `server`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
        }
    }

    /// The system identity named `name`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::UnknownSystemIdentity`] when there is none.
    pub fn parse(name: &str) -> Result<Self, InvalidValue> {
        Self::ALL
            .into_iter()
            .find(|identity| identity.as_str() == name)
            .ok_or(InvalidValue::UnknownSystemIdentity)
    }
}

impl fmt::Display for SystemIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An identity, written `kind:name`: `admin:ana`, `system:server`, `extension:acme/seo`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IdentityId {
    /// An admin identity.
    Admin(IdentityName),
    /// A system identity.
    System(SystemIdentity),
    /// An extension identity.
    Extension(ExtensionId),
}

impl IdentityId {
    /// Parses `kind:name`.
    ///
    /// ```
    /// # use domain::policy::{IdentityId, IdentityKind};
    /// let id = IdentityId::parse("extension:acme/seo").map(|id| id.kind());
    /// assert_eq!(id, Ok(IdentityKind::Extension));
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NotAnIdentity`] without a known kind, or the error of the name.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        match value.split_once(':') {
            Some(("admin", name)) => IdentityName::new(name).map(Self::Admin),
            Some(("system", name)) => SystemIdentity::parse(name).map(Self::System),
            Some(("extension", name)) => ExtensionId::parse(name).map(Self::Extension),
            _ => Err(InvalidValue::NotAnIdentity),
        }
    }

    /// The identity's kind.
    #[must_use]
    pub const fn kind(&self) -> IdentityKind {
        match self {
            Self::Admin(_) => IdentityKind::Admin,
            Self::System(_) => IdentityKind::System,
            Self::Extension(_) => IdentityKind::Extension,
        }
    }
}

impl fmt::Display for IdentityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admin(name) => write!(f, "admin:{name}"),
            Self::System(name) => write!(f, "system:{name}"),
            Self::Extension(id) => write!(f, "extension:{id}"),
        }
    }
}

/// A person's name as shown to people: 1–200 characters, no control characters, no surrounding
/// whitespace. It is never written to diagnostics or problems (FR-012).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisplayName(String);

impl DisplayName {
    /// The most characters a display name may have.
    pub const MAX: usize = 200;

    /// Checks a display name.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], [`InvalidValue::ControlCharacter`],
    /// or [`InvalidValue::SurroundingWhitespace`].
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
        crate::configuration::text(value.into(), Self::MAX, false).map(Self)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for DisplayName {
    /// Hides the name, so a display name never reaches diagnostics through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DisplayName(..)")
    }
}
