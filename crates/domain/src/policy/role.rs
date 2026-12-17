//! Grants, roles, and admin identities (data-model.md `Condition` to `AdminIdentity`).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::{
    Action, DEFAULT_ROLES_FILE, DisplayName, IdentityName, ItemKind, Question, Resource, RoleName,
    RuleId, Scope, SigningKey, Status,
};
use crate::configuration::InvalidValue;

/// Limits on the items an item action is granted for. The default limits nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Condition {
    /// Only items the acting identity owns.
    pub own: bool,
    /// Only items of these kinds; empty means any kind.
    pub kinds: BTreeSet<ItemKind>,
    /// Only items in these statuses; empty means any status.
    pub statuses: BTreeSet<Status>,
}

impl Condition {
    /// Whether the condition limits nothing.
    #[must_use]
    pub fn is_any(&self) -> bool {
        *self == Self::default()
    }

    /// The condition as written in rule identifiers: `own,kinds=post|page,statuses=draft`, or
    /// empty when it limits nothing.
    fn label(&self) -> String {
        let join = |names: Vec<&str>| names.join("|");
        let parts: Vec<String> = [
            self.own.then(|| "own".to_owned()),
            (!self.kinds.is_empty()).then(|| {
                format!(
                    "kinds={}",
                    join(self.kinds.iter().map(|k| k.as_str()).collect())
                )
            }),
            (!self.statuses.is_empty()).then(|| {
                format!(
                    "statuses={}",
                    join(self.statuses.iter().map(|s| s.as_str()).collect())
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        parts.join(",")
    }
}

/// One action a role allows, limited by a condition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Grant {
    action: Action,
    condition: Condition,
}

impl Grant {
    /// A grant of `action` under `condition`.
    ///
    /// ```
    /// # use domain::policy::{Action, Condition, Grant};
    /// assert!(Grant::new(Action::MediaUpload, Condition::default()).is_ok());
    /// let own = Condition { own: true, ..Condition::default() };
    /// assert!(Grant::new(Action::MediaUpload, own).is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::ConditionOnSiteAction`] when a site action is limited: conditions describe
    /// items. [`InvalidValue::PathActionInRole`] for an action on paths, which only signer rules
    /// and Cedar files allow.
    pub fn new(action: Action, condition: Condition) -> Result<Self, InvalidValue> {
        if action.scope() == Scope::Path {
            Err(InvalidValue::PathActionInRole)
        } else if action.scope() == Scope::Site && !condition.is_any() {
            Err(InvalidValue::ConditionOnSiteAction)
        } else {
            Ok(Self { action, condition })
        }
    }

    /// The action granted.
    #[must_use]
    pub const fn action(&self) -> Action {
        self.action
    }

    /// The limits on the items it is granted for.
    #[must_use]
    pub const fn condition(&self) -> &Condition {
        &self.condition
    }

    /// Whether this grant, held by the identity asking, allows `question`: the same action, and
    /// for an item, an item that meets the condition.
    #[must_use]
    pub fn allows(&self, question: &Question) -> bool {
        self.action == question.action
            && match &question.resource {
                Resource::Site => true,
                Resource::Path(_) => false,
                Resource::Item {
                    kind,
                    owner,
                    status,
                } => {
                    (!self.condition.own || *owner == question.identity)
                        && (self.condition.kinds.is_empty() || self.condition.kinds.contains(kind))
                        && (self.condition.statuses.is_empty()
                            || self.condition.statuses.contains(status))
                }
            }
    }
}

/// A named set of grants, which may include other roles' grants.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Role {
    name: RoleName,
    description: Option<DisplayName>,
    includes: BTreeSet<RoleName>,
    grants: BTreeSet<Grant>,
    source: String,
}

impl Role {
    /// A role defined in [`DEFAULT_ROLES_FILE`]. Repeated grants count once, and their order
    /// does not matter.
    #[must_use]
    pub fn new(
        name: RoleName,
        description: Option<DisplayName>,
        includes: BTreeSet<RoleName>,
        grants: impl IntoIterator<Item = Grant>,
    ) -> Self {
        Self {
            name,
            description,
            includes,
            grants: grants.into_iter().collect(),
            source: DEFAULT_ROLES_FILE.to_owned(),
        }
    }

    /// This role, defined in the file `source`, written relative to the site repository, such
    /// as `policy/editors.toml`.
    #[must_use]
    pub fn defined_in(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }

    /// The role's name.
    #[must_use]
    pub const fn name(&self) -> &RoleName {
        &self.name
    }

    /// What the role is for.
    #[must_use]
    pub const fn description(&self) -> Option<&DisplayName> {
        self.description.as_ref()
    }

    /// The roles whose grants this role also has.
    #[must_use]
    pub const fn includes(&self) -> &BTreeSet<RoleName> {
        &self.includes
    }

    /// The role's own grants, in order.
    pub fn grants(&self) -> impl Iterator<Item = &Grant> {
        self.grants.iter()
    }

    /// The file the role is defined in, relative to the site repository.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The identifier of the rule `grant` of this role becomes:
    /// `<source>#<role>:<action>`, followed by `[<condition>]` when it limits the items, such as
    /// `policy/roles.toml#author:content.publish[own,kinds=post]`. It depends only on what the
    /// grant says, never on where it is written (FR-013, FR-018).
    ///
    /// ```
    /// # use std::collections::BTreeSet;
    /// # use domain::policy::*;
    /// # fn main() -> Result<(), domain::configuration::InvalidValue> {
    /// let grant = Grant::new(Action::MediaUpload, Condition::default())?;
    /// let role = Role::new(RoleName::new("author")?, None, BTreeSet::new(), [grant.clone()]);
    /// assert_eq!(role.rule(&grant).as_str(), "policy/roles.toml#author:media.upload");
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn rule(&self, grant: &Grant) -> RuleId {
        let mut id = format!("{}#{}:{}", self.source, self.name, grant.action);
        let label = grant.condition.label();
        if !label.is_empty() {
            let _ = write!(id, "[{label}]");
        }
        RuleId::new(id)
    }
}

/// A person who administers or authors the site, and their roles.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdminIdentity {
    name: IdentityName,
    display: DisplayName,
    roles: BTreeSet<RoleName>,
    disabled: bool,
    keys: Vec<SigningKey>,
}

impl AdminIdentity {
    /// The admin `admin:<name>`, shown as `display`, holding `roles` and no signing key; a
    /// disabled admin is denied everything.
    #[must_use]
    pub const fn new(
        name: IdentityName,
        display: DisplayName,
        roles: BTreeSet<RoleName>,
        disabled: bool,
    ) -> Self {
        Self {
            name,
            display,
            roles,
            disabled,
            keys: Vec::new(),
        }
    }

    /// This admin, signing commits with any of `keys` and no others.
    #[must_use]
    pub fn with_keys(mut self, keys: Vec<SigningKey>) -> Self {
        self.keys = keys;
        self
    }

    /// The keys the admin signs commits with.
    #[must_use]
    pub fn keys(&self) -> &[SigningKey] {
        &self.keys
    }

    /// The name in `admin:<name>`.
    #[must_use]
    pub const fn name(&self) -> &IdentityName {
        &self.name
    }

    /// The name shown to people.
    #[must_use]
    pub const fn display(&self) -> &DisplayName {
        &self.display
    }

    /// The roles held.
    #[must_use]
    pub const fn roles(&self) -> &BTreeSet<RoleName> {
        &self.roles
    }

    /// Whether the admin is disabled.
    #[must_use]
    pub const fn disabled(&self) -> bool {
        self.disabled
    }
}
