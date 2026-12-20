//! What an extension may be allowed to use (specs/021-extension-sandbox-host research R6, R7).

use std::collections::BTreeMap;
use std::fmt;

/// The right to use one part of the host interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// To write lines to the site's log.
    Log,
}

impl Capability {
    /// Every capability there is.
    pub const ALL: &'static [Self] = &[Self::Log];

    /// The name in manifests and in the policy.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Log => "log",
        }
    }

    /// The capability named `name`.
    ///
    /// ```
    /// use domain::extension::Capability;
    ///
    /// assert_eq!(Capability::named("log"), Some(Capability::Log));
    /// assert_eq!(Capability::named("everything"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }

    /// The module that an extension imports this part of the host interface from.
    #[must_use]
    pub const fn import_module(self) -> &'static str {
        match self {
            Self::Log => "whispercms:log",
        }
    }

    /// What it allows, for the administrator who decides.
    #[must_use]
    pub const fn allows(self) -> &'static str {
        match self {
            Self::Log => "write lines to the site's log",
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether an extension can do without a capability that it requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    /// It cannot, and is not loaded without it.
    Required,
    /// It can.
    Optional,
}

impl Need {
    /// The name in manifests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Optional => "optional",
        }
    }

    /// The need named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [Self::Required, Self::Optional]
            .into_iter()
            .find(|one| one.as_str() == name)
    }
}

/// The capabilities that a manifest requests.
pub type Requests = BTreeMap<Capability, Need>;
