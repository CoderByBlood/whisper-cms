//! The validated policy set (data-model.md `PolicySet`).

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Action, AdminIdentity, ExtensionId, Grant, Grants, IdentityId, IdentityKind, IdentityName,
    KeyFingerprint, Publisher, Role, RoleName, SignerRule, SystemIdentity,
};
use crate::configuration::InvalidValue;
use crate::extension::Capability;
use crate::proposal::ScriptSources;

/// Which extensions an assignment of roles applies to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtensionSelector {
    /// Every extension, written `"*"`.
    All,
    /// One extension.
    One(ExtensionId),
}

/// What the policy set says about one identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The roles it holds directly.
    pub roles: BTreeSet<RoleName>,
    /// Whether it is disabled; only admins can be.
    pub disabled: bool,
}

/// Roles and the identities that hold them, checked against the rules every policy must meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicySet {
    roles: BTreeMap<RoleName, Role>,
    admins: BTreeMap<IdentityName, AdminIdentity>,
    systems: BTreeMap<SystemIdentity, BTreeSet<RoleName>>,
    extensions: BTreeMap<ExtensionSelector, BTreeSet<RoleName>>,
    signers: Vec<SignerRule>,
    publishers: BTreeMap<IdentityName, Publisher>,
    grants: BTreeMap<ExtensionId, Grants>,
}

impl PolicySet {
    /// A policy set of `roles`, `admins`, the roles of system identities and extensions, and the
    /// rules on who may change which paths of the site repository.
    ///
    /// # Errors
    ///
    /// Every broken rule, in this order: [`InvalidValue::DuplicateRole`] and
    /// [`InvalidValue::DuplicateIdentity`]; [`InvalidValue::DuplicateKey`] for each key two admins
    /// hold; [`InvalidValue::UnknownRole`] for each role, and [`InvalidValue::UnknownAdmin`] for
    /// each admin of a signer rule, named but not defined; [`InvalidValue::RoleCycle`] for each cycle of included roles;
    /// [`InvalidValue::ForbiddenGrant`] for each role given to a kind of identity that may never
    /// be allowed one of its actions, directly or through included roles (research R5); and, when
    /// nothing else is wrong, [`InvalidValue::NoAdministrator`] when no enabled admin may change
    /// policy.
    pub fn new(
        roles: Vec<Role>,
        admins: Vec<AdminIdentity>,
        systems: BTreeMap<SystemIdentity, BTreeSet<RoleName>>,
        extensions: BTreeMap<ExtensionSelector, BTreeSet<RoleName>>,
        signers: Vec<SignerRule>,
    ) -> Result<Self, Vec<InvalidValue>> {
        let mut errors = Vec::new();
        let mut role_map = BTreeMap::new();
        for role in roles {
            let name = role.name().clone();
            if role_map.insert(name.clone(), role).is_some() {
                errors.push(InvalidValue::DuplicateRole { role: name });
            }
        }
        let mut admin_map = BTreeMap::new();
        for admin in admins {
            let name = admin.name().clone();
            if admin_map.insert(name.clone(), admin).is_some() {
                errors.push(InvalidValue::DuplicateIdentity {
                    identity: IdentityId::Admin(name),
                });
            }
        }
        let set = Self {
            roles: role_map,
            admins: admin_map,
            systems,
            extensions,
            signers,
            publishers: BTreeMap::new(),
            grants: BTreeMap::new(),
        };
        errors.extend(set.duplicate_keys());
        errors.extend(set.unknown_roles());
        errors.extend(set.unknown_admins());
        errors.extend(set.cycles());
        errors.extend(set.forbidden_grants());
        if errors.is_empty() && !set.has_administrator() {
            errors.push(InvalidValue::NoAdministrator);
        }
        if errors.is_empty() {
            Ok(set)
        } else {
            Err(errors)
        }
    }

    /// This set with the publishers whose extensions the site accepts, in place of any it had.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::DuplicatePublisher`] for each publisher given twice, and
    /// [`InvalidValue::KeyOfTwoPublishers`] for each key that two have.
    pub fn with_publishers(
        mut self,
        publishers: Vec<Publisher>,
    ) -> Result<Self, Vec<InvalidValue>> {
        let mut errors = Vec::new();
        let mut map = BTreeMap::new();
        for publisher in publishers {
            let name = publisher.name().clone();
            if map.insert(name.clone(), publisher).is_some() {
                errors.push(InvalidValue::DuplicatePublisher { publisher: name });
            }
        }
        let mut holders: BTreeMap<&KeyFingerprint, &IdentityName> = BTreeMap::new();
        for (name, publisher) in &map {
            for key in publisher.keys() {
                let first = *holders.entry(key.fingerprint()).or_insert(name);
                if first != name {
                    errors.push(InvalidValue::KeyOfTwoPublishers {
                        key: key.fingerprint().clone(),
                        first: first.clone(),
                    });
                }
            }
        }
        if errors.is_empty() {
            self.publishers = map;
            Ok(self)
        } else {
            Err(errors)
        }
    }

    /// This set with the capabilities that the site grants its extensions, in place of any it had.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::DuplicateGrants`] for each extension given twice.
    pub fn with_grants(mut self, grants: Vec<Grants>) -> Result<Self, Vec<InvalidValue>> {
        let mut errors = Vec::new();
        self.grants = BTreeMap::new();
        for one in grants {
            let extension = one.extension().clone();
            if self.grants.insert(extension.clone(), one).is_some() {
                errors.push(InvalidValue::DuplicateGrants { extension });
            }
        }
        if errors.is_empty() {
            Ok(self)
        } else {
            Err(errors)
        }
    }

    /// The grants of every extension that has any, in the order of their names.
    pub fn grants(&self) -> impl Iterator<Item = &Grants> {
        self.grants.values()
    }

    /// The grants of `extension`, if it has any.
    #[must_use]
    pub fn grants_for(&self, extension: &ExtensionId) -> Option<&Grants> {
        self.grants.get(extension)
    }

    /// The capabilities that the site grants `extension`.
    #[must_use]
    pub fn granted(&self, extension: &ExtensionId) -> BTreeSet<Capability> {
        self.grants
            .get(extension)
            .map_or_else(BTreeSet::new, |one| one.capabilities().clone())
    }

    /// The addresses that the site lets the scripts of `extension` come from.
    #[must_use]
    pub fn scripts(&self, extension: &ExtensionId) -> ScriptSources {
        self.grants
            .get(extension)
            .map_or_else(ScriptSources::default, |one| one.scripts().clone())
    }

    /// The publishers whose extensions the site accepts, in name order.
    pub fn publishers(&self) -> impl Iterator<Item = &Publisher> {
        self.publishers.values()
    }

    /// The publisher `name`, if the site accepts their extensions.
    #[must_use]
    pub fn publisher(&self, name: &IdentityName) -> Option<&Publisher> {
        self.publishers.get(name)
    }

    /// Every role, in name order.
    pub fn roles(&self) -> impl Iterator<Item = &Role> {
        self.roles.values()
    }

    /// The role named `name`.
    #[must_use]
    pub fn role(&self, name: &RoleName) -> Option<&Role> {
        self.roles.get(name)
    }

    /// Every admin, in name order.
    pub fn admins(&self) -> impl Iterator<Item = &AdminIdentity> {
        self.admins.values()
    }

    /// The roles of each system identity named in the set.
    #[must_use]
    pub const fn systems(&self) -> &BTreeMap<SystemIdentity, BTreeSet<RoleName>> {
        &self.systems
    }

    /// The roles of every extension (`All`) and of particular extensions.
    #[must_use]
    pub const fn extensions(&self) -> &BTreeMap<ExtensionSelector, BTreeSet<RoleName>> {
        &self.extensions
    }

    /// What the set says about `identity`, if it knows it. An extension holds the roles given to
    /// every extension and those given to it by name.
    #[must_use]
    pub fn identity(&self, identity: &IdentityId) -> Option<Member> {
        match identity {
            IdentityId::Admin(name) => self.admins.get(name).map(|admin| Member {
                roles: admin.roles().clone(),
                disabled: admin.disabled(),
            }),
            IdentityId::System(system) => self.systems.get(system).map(|roles| Member {
                roles: roles.clone(),
                disabled: false,
            }),
            IdentityId::Extension(id) => {
                let all = self.extensions.get(&ExtensionSelector::All);
                let one = self.extensions.get(&ExtensionSelector::One(id.clone()));
                (all.is_some() || one.is_some()).then(|| Member {
                    roles: all.into_iter().chain(one).flatten().cloned().collect(),
                    disabled: false,
                })
            }
        }
    }

    /// The rules on who may change which paths of the site repository, in the order given.
    #[must_use]
    pub fn signer_rules(&self) -> &[SignerRule] {
        &self.signers
    }

    /// The admin who signs with the key of fingerprint `key`, disabled or not.
    #[must_use]
    pub fn signer(&self, key: &KeyFingerprint) -> Option<&AdminIdentity> {
        self.admins
            .values()
            .find(|admin| admin.keys().iter().any(|held| held.fingerprint() == key))
    }

    /// Every grant that holding `roles` gives, directly or through included roles, with the
    /// role that defines it, in role-name order.
    #[must_use]
    pub fn grants_of(&self, roles: &BTreeSet<RoleName>) -> Vec<(&Role, &Grant)> {
        self.closure(roles)
            .into_iter()
            .filter_map(|name| self.roles.get(name))
            .flat_map(|role| role.grants().map(move |grant| (role, grant)))
            .collect()
    }

    /// `roles` and every role they include, transitively.
    fn closure<'a>(&'a self, roles: &'a BTreeSet<RoleName>) -> BTreeSet<&'a RoleName> {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<&RoleName> = roles.iter().collect();
        while let Some(name) = pending.pop() {
            if seen.insert(name) {
                pending.extend(self.roles.get(name).into_iter().flat_map(Role::includes));
            }
        }
        seen
    }

    /// Each role named by an included role or an identity that is not defined.
    fn unknown_roles(&self) -> Vec<InvalidValue> {
        let named = self
            .roles
            .values()
            .flat_map(Role::includes)
            .chain(self.admins.values().flat_map(AdminIdentity::roles))
            .chain(self.systems.values().flatten())
            .chain(self.extensions.values().flatten())
            .chain(self.signers.iter().flat_map(SignerRule::roles));
        let unknown: BTreeSet<&RoleName> = named
            .filter(|name| !self.roles.contains_key(*name))
            .collect();
        unknown
            .into_iter()
            .map(|role| InvalidValue::UnknownRole { role: role.clone() })
            .collect()
    }

    /// Each admin named by a signer rule that is not defined.
    fn unknown_admins(&self) -> Vec<InvalidValue> {
        let unknown: BTreeSet<&IdentityName> = self
            .signers
            .iter()
            .flat_map(SignerRule::admins)
            .filter(|name| !self.admins.contains_key(*name))
            .collect();
        unknown
            .into_iter()
            .map(|admin| InvalidValue::UnknownAdmin {
                admin: admin.clone(),
            })
            .collect()
    }

    /// Each key held by a second admin, with the first admin, in name order, who holds it.
    fn duplicate_keys(&self) -> Vec<InvalidValue> {
        let mut holders: BTreeMap<&KeyFingerprint, &IdentityName> = BTreeMap::new();
        let mut found = Vec::new();
        for (name, admin) in &self.admins {
            for key in admin.keys() {
                let first = *holders.entry(key.fingerprint()).or_insert(name);
                if first != name {
                    found.push(InvalidValue::DuplicateKey {
                        key: key.fingerprint().clone(),
                        first: first.clone(),
                        second: name.clone(),
                    });
                }
            }
        }
        found
    }

    /// Each cycle of included roles, once, starting at its first role in name order.
    fn cycles(&self) -> Vec<InvalidValue> {
        let mut found = BTreeSet::new();
        for start in self.roles.keys() {
            let mut path = vec![start];
            self.walk(start, &mut path, &mut found);
        }
        found
            .into_iter()
            .map(|roles| InvalidValue::RoleCycle { roles })
            .collect()
    }

    /// Follows the includes of the last role of `path`, recording cycles back to its start.
    fn walk<'a>(
        &'a self,
        start: &RoleName,
        path: &mut Vec<&'a RoleName>,
        found: &mut BTreeSet<Vec<RoleName>>,
    ) {
        let last = path.last().copied();
        let includes = last
            .and_then(|name| self.roles.get(name))
            .into_iter()
            .flat_map(Role::includes);
        for next in includes {
            if next == start {
                // Only the rotation that starts at its smallest role is kept, so each cycle is
                // reported once.
                if path.iter().all(|name| *name >= start) {
                    found.insert(path.iter().map(|name| (*name).clone()).collect());
                }
            } else if !path.contains(&next) {
                path.push(next);
                self.walk(start, path, found);
                path.pop();
            }
        }
    }

    /// Each role given to a kind of identity that may never be allowed one of its actions.
    fn forbidden_grants(&self) -> Vec<InvalidValue> {
        let admins = self
            .admins
            .values()
            .map(|admin| (IdentityKind::Admin, admin.roles()));
        let systems = self
            .systems
            .values()
            .map(|roles| (IdentityKind::System, roles));
        let extensions = self
            .extensions
            .values()
            .map(|roles| (IdentityKind::Extension, roles));
        let mut found = BTreeSet::new();
        for (kind, roles) in admins.chain(systems).chain(extensions) {
            for role in roles {
                let single = BTreeSet::from([role.clone()]);
                for (_, grant) in self.grants_of(&single) {
                    if !grant.action().allowed_kinds().contains(&kind) {
                        found.insert((role.clone(), grant.action(), kind));
                    }
                }
            }
        }
        found
            .into_iter()
            .map(|(role, action, kind)| InvalidValue::ForbiddenGrant { role, action, kind })
            .collect()
    }

    /// Whether an enabled admin's roles grant [`Action::PolicyChange`].
    fn has_administrator(&self) -> bool {
        self.admins.values().any(|admin| {
            !admin.disabled()
                && self
                    .grants_of(admin.roles())
                    .iter()
                    .any(|(_, grant)| grant.action() == Action::PolicyChange)
        })
    }
}
