//! Questions and the decisions that answer them (data-model.md `Resource` to `Decision`).

use std::fmt;

use super::{Action, IdentityId, ItemKind, PolicyFingerprint, Scope, Status};

/// What an action is asked about.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Resource {
    /// The site as a whole.
    Site,
    /// One item.
    Item {
        /// Its kind.
        kind: ItemKind,
        /// The identity that owns it.
        owner: IdentityId,
        /// Its publication status.
        status: Status,
    },
    /// One path of the site repository, relative to its top.
    Path(String),
}

impl Resource {
    /// The scope of actions that act on this resource.
    #[must_use]
    pub const fn scope(&self) -> Scope {
        match self {
            Self::Site => Scope::Site,
            Self::Item { .. } => Scope::Item,
            Self::Path(_) => Scope::Path,
        }
    }
}

/// May `identity` perform `action` on `resource`?
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Question {
    /// Who asks.
    pub identity: IdentityId,
    /// What they want to do.
    pub action: Action,
    /// What they want to do it to.
    pub resource: Resource,
}

/// The identifier of one policy rule: the `@id` of a Cedar policy, such as
/// `policy/roles.toml#author:content.publish[own,kinds=post]` or `policy/editors.cedar#2`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId(String);

impl RuleId {
    /// The rule named `id`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a question was answered as it was.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    /// A rule allows it, and none forbids it.
    Granted {
        /// The deciding rule.
        rule: RuleId,
    },
    /// No rule allows it (default deny).
    NotGranted,
    /// A Cedar `forbid` rule forbids it.
    ForbiddenByPolicy {
        /// The deciding rule.
        rule: RuleId,
    },
    /// The constitution forbids this kind of identity the action, whatever policy says.
    Forbidden,
    /// The identity is disabled.
    Disabled,
    /// The policy set does not know the identity.
    UnknownIdentity,
    /// The resource does not suit the action: an item for a site action, or the reverse.
    WrongResource,
}

impl Reason {
    /// The reason's name in metrics and reports, such as `not-granted`.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Granted { .. } => "granted",
            Self::NotGranted => "not-granted",
            Self::ForbiddenByPolicy { .. } => "forbidden-by-policy",
            Self::Forbidden => "forbidden",
            Self::Disabled => "disabled",
            Self::UnknownIdentity => "unknown-identity",
            Self::WrongResource => "wrong-resource",
        }
    }

    /// The deciding rule, when a rule decided.
    #[must_use]
    pub const fn rule(&self) -> Option<&RuleId> {
        match self {
            Self::Granted { rule } | Self::ForbiddenByPolicy { rule } => Some(rule),
            _ => None,
        }
    }
}

/// The answer to a question, attributed to its identity and its deciding rule (FR-011, FR-012).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    question: Question,
    reason: Reason,
    policy: PolicyFingerprint,
}

impl Decision {
    /// The answer to `question` for `reason`, under the policy set `policy`.
    #[must_use]
    pub const fn new(question: Question, reason: Reason, policy: PolicyFingerprint) -> Self {
        Self {
            question,
            reason,
            policy,
        }
    }

    /// The question answered.
    #[must_use]
    pub const fn question(&self) -> &Question {
        &self.question
    }

    /// Whether the action is allowed: only when a rule grants it.
    #[must_use]
    pub const fn allowed(&self) -> bool {
        matches!(self.reason, Reason::Granted { .. })
    }

    /// Why.
    #[must_use]
    pub const fn reason(&self) -> &Reason {
        &self.reason
    }

    /// The fingerprint of the policy set that decided.
    #[must_use]
    pub const fn policy(&self) -> PolicyFingerprint {
        self.policy
    }
}
