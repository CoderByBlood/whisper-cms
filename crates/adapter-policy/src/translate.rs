//! The TOML-derived policy set as Cedar policies and entities (research R6).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::str::FromStr;

use cedar_policy::{Entity, EntityId, EntityTypeName, EntityUid, RestrictedExpression};
use domain::policy::{
    Action, Grant, IdentityId, IdentityKind, IdentityName, PathPattern, PolicySet, RoleName,
    RuleId, SignerRule,
};

use crate::schema::NAMESPACE;

/// `text` as a Cedar string literal.
fn literal(text: &str) -> String {
    format!("\"{}\"", text.escape_default())
}

/// The Cedar policies of the grants and signer rules of `set`, one `permit` for each, and the
/// rule identifier of each, in the same order.
pub fn policies(set: &PolicySet) -> (String, Vec<RuleId>) {
    let mut text = String::new();
    let mut rules = Vec::new();
    for role in set.roles() {
        for grant in role.grants() {
            let _ = writeln!(
                text,
                "permit(principal in {NAMESPACE}::Role::{}, action == {NAMESPACE}::Action::{}, \
                 resource){};",
                literal(role.name().as_str()),
                literal(grant.action().as_str()),
                when(grant)
            );
            rules.push(role.rule(grant));
        }
    }
    for rule in set.signer_rules() {
        let _ = writeln!(
            text,
            "permit(principal, action == {NAMESPACE}::Action::{}, resource) when {{ ({}) && ({}) \
             }};",
            literal(Action::RepositoryChange.as_str()),
            signers(rule),
            paths(rule)
        );
        rules.push(rule.rule());
    }
    (text, rules)
}

/// The condition that the principal is one of the signers of `rule`.
fn signers(rule: &SignerRule) -> String {
    let roles = rule
        .roles()
        .iter()
        .map(RoleName::as_str)
        .map(|role| ("Role", role));
    let admins = rule
        .admins()
        .iter()
        .map(IdentityName::as_str)
        .map(|admin| ("Admin", admin));
    roles
        .chain(admins)
        .map(|(kind, name)| format!("principal in {NAMESPACE}::{kind}::{}", literal(name)))
        .collect::<Vec<_>>()
        .join(" || ")
}

/// The condition that the path matches a pattern of `rule`. In a Cedar pattern, as in a
/// [`PathPattern`], `*` matches any characters.
fn paths(rule: &SignerRule) -> String {
    rule.paths()
        .iter()
        .map(PathPattern::as_str)
        .map(|pattern| format!("context.path like {}", literal(pattern)))
        .collect::<Vec<_>>()
        .join(" || ")
}

/// The `when` clause of a grant's condition, or nothing when it limits nothing.
fn when(grant: &Grant) -> String {
    let condition = grant.condition();
    let set = |names: Vec<&str>| {
        let names: Vec<String> = names.into_iter().map(literal).collect();
        format!("[{}]", names.join(", "))
    };
    let clauses: Vec<String> = [
        condition
            .own
            .then(|| "context.item.owner == principal.id".to_owned()),
        (!condition.kinds.is_empty()).then(|| {
            let kinds = condition.kinds.iter().map(|k| k.as_str()).collect();
            format!("{}.contains(context.item.kind)", set(kinds))
        }),
        (!condition.statuses.is_empty()).then(|| {
            let statuses = condition.statuses.iter().map(|s| s.as_str()).collect();
            format!("{}.contains(context.item.status)", set(statuses))
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    if clauses.is_empty() {
        String::new()
    } else {
        format!(" when {{ {} }}", clauses.join(" && "))
    }
}

/// The Cedar names WhisperCMS uses, parsed once.
#[derive(Clone, Debug)]
pub struct Names {
    role: EntityTypeName,
    admin: EntityTypeName,
    system: EntityTypeName,
    extension: EntityTypeName,
    actions: BTreeMap<Action, EntityUid>,
    site: EntityUid,
}

impl Names {
    /// The names, or `None` if Cedar refuses one of them.
    pub fn new() -> Option<Self> {
        ["Role", "Admin", "System", "Extension", "Action", "Site"]
            .iter()
            .map(|name| EntityTypeName::from_str(&format!("{NAMESPACE}::{name}")).ok())
            .collect::<Option<Vec<_>>>()
            .and_then(|names| <[EntityTypeName; 6]>::try_from(names).ok())
            .map(|[role, admin, system, extension, action, site]| Self {
                actions: Action::ALL
                    .into_iter()
                    .map(|a| (a, uid(&action, a.as_str())))
                    .collect(),
                site: uid(&site, "site"),
                role,
                admin,
                system,
                extension,
            })
    }

    /// The entity type of identities of `kind`.
    pub const fn kind(&self, kind: IdentityKind) -> &EntityTypeName {
        match kind {
            IdentityKind::Admin => &self.admin,
            IdentityKind::System => &self.system,
            IdentityKind::Extension => &self.extension,
        }
    }

    /// The identity kind of the entity type `name`, if it is one.
    pub fn kind_of(&self, name: &EntityTypeName) -> Option<IdentityKind> {
        IdentityKind::ALL
            .into_iter()
            .find(|kind| self.kind(*kind) == name)
    }

    /// The entity of `action`.
    pub fn action(&self, action: Action) -> Option<&EntityUid> {
        self.actions.get(&action)
    }

    /// The site entity.
    pub const fn site(&self) -> &EntityUid {
        &self.site
    }

    /// The entity of `identity`.
    pub fn principal(&self, identity: &IdentityId) -> EntityUid {
        let name = match identity {
            IdentityId::Admin(name) => name.to_string(),
            IdentityId::System(system) => system.to_string(),
            IdentityId::Extension(id) => id.to_string(),
        };
        uid(self.kind(identity.kind()), &name)
    }

    /// The role entities of `roles`.
    fn roles<'a>(&self, roles: impl Iterator<Item = &'a RoleName>) -> HashSet<EntityUid> {
        roles.map(|role| uid(&self.role, role.as_str())).collect()
    }

    /// The entity of `identity`, a member of `roles`, with its identifier as `id`.
    pub fn identity<'a>(
        &self,
        identity: &IdentityId,
        roles: impl Iterator<Item = &'a RoleName>,
    ) -> Option<Entity> {
        let attributes = HashMap::from([(
            "id".to_owned(),
            RestrictedExpression::new_string(identity.to_string()),
        )]);
        Entity::new(self.principal(identity), attributes, self.roles(roles)).ok()
    }

    /// The entities of every role, each a member of the roles it includes.
    pub fn role_entities(&self, set: &PolicySet) -> Vec<Entity> {
        set.roles()
            .map(|role| {
                Entity::new_no_attrs(
                    uid(&self.role, role.name().as_str()),
                    self.roles(role.includes().iter()),
                )
            })
            .collect()
    }

    /// The entities of every admin and system identity of `set`.
    pub fn member_entities(&self, set: &PolicySet) -> Vec<Entity> {
        let admins = set.admins().filter_map(|admin| {
            self.identity(
                &IdentityId::Admin(admin.name().clone()),
                admin.roles().iter(),
            )
        });
        let systems = set.systems().iter().filter_map(|(system, roles)| {
            self.identity(&IdentityId::System(*system), roles.iter())
        });
        admins.chain(systems).collect()
    }
}

/// The entity `id` of type `type_name`.
fn uid(type_name: &EntityTypeName, id: &str) -> EntityUid {
    EntityUid::from_type_name_and_id(type_name.clone(), EntityId::new(id))
}
