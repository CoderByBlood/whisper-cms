//! Policy sets and questions for the Cedar adapter's tests.

#![expect(
    dead_code,
    reason = "each test file uses only part of the support module"
)]

use std::collections::{BTreeMap, BTreeSet};

use adapter_policy::{CedarEngine, CedarPolicies};
use application::configuration::Invalid;
use application::policy::{
    CedarSource, Identities, LoadedPolicy, PolicyEngine, authorize, default_roles, default_signers,
};
use domain::configuration::InvalidValue;
use domain::policy::{
    Action, AdminIdentity, Decision, DisplayName, ExtensionSelector, IdentityId, IdentityName,
    ItemKind, PolicySet, Question, Resource, Role, RoleName, SignerRule, Status, SystemIdentity,
};
use testkit::fakes::FakeMetrics;

/// Role names.
pub fn names(names: &[&str]) -> Result<BTreeSet<RoleName>, InvalidValue> {
    names.iter().map(|n| RoleName::new(*n)).collect()
}

/// An enabled admin `admin:<name>` holding `roles`.
pub fn admin(name: &str, roles: &[&str]) -> Result<AdminIdentity, InvalidValue> {
    Ok(AdminIdentity::new(
        IdentityName::new(name)?,
        DisplayName::new(format!("Person {name}"))?,
        names(roles)?,
        false,
    ))
}

/// [`set_with`] the signer rules `whisper init` writes.
pub fn set(roles: Vec<Role>, admins: Vec<AdminIdentity>) -> Result<PolicySet, String> {
    set_with(roles, admins, default_signers())
}

/// A policy set of `roles`, `admins`, and `signers`, with the server holding `server` and every extension
/// `extension`, when those roles exist.
pub fn set_with(
    roles: Vec<Role>,
    admins: Vec<AdminIdentity>,
    signers: Vec<SignerRule>,
) -> Result<PolicySet, String> {
    let has = |name: &str| roles.iter().any(|r| r.name().as_str() == name);
    let systems = if has("server") {
        BTreeMap::from([(
            SystemIdentity::Server,
            names(&["server"]).map_err(|e| e.to_string())?,
        )])
    } else {
        BTreeMap::new()
    };
    let extensions = if has("extension") {
        BTreeMap::from([(
            ExtensionSelector::All,
            names(&["extension"]).map_err(|e| e.to_string())?,
        )])
    } else {
        BTreeMap::new()
    };
    PolicySet::new(roles, admins, systems, extensions, signers).map_err(|e| format!("{e:?}"))
}

/// The default roles, with one admin per default admin role, named after it, and `admin:ana`
/// as administrator.
pub fn default_set() -> Result<PolicySet, String> {
    let admins = ["contributor", "author", "editor", "administrator"]
        .iter()
        .map(|role| admin(role, &[role]))
        .chain([admin("ana", &["administrator"])])
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    set(default_roles(), admins)
}

/// The starter identities of `whisper init`, for `admin:ana`.
pub fn starter() -> Result<Identities, InvalidValue> {
    Ok(Identities::starter(
        IdentityName::new("ana")?,
        DisplayName::new("Ana")?,
        Vec::new(),
    ))
}

/// `set` compiled by Cedar with the Cedar files `files` (name and text), and its fingerprint.
pub fn load(
    set: PolicySet,
    files: &[(&str, &str)],
) -> Result<LoadedPolicy<CedarPolicies>, Invalid> {
    let cedar = cedar(files);
    let compiled = CedarEngine.compile(&set, &cedar)?;
    let fingerprint = set.fingerprint(&CedarEngine.canonical(&compiled));
    Ok(LoadedPolicy {
        set,
        compiled,
        fingerprint,
        files: Vec::new(),
    })
}

/// Cedar sources from names and texts, in the temporary directory's `policy/`.
pub fn cedar(files: &[(&str, &str)]) -> Vec<CedarSource> {
    files
        .iter()
        .map(|(name, text)| CedarSource {
            path: std::env::temp_dir().join("policy").join(name),
            text: (*text).to_owned(),
        })
        .collect()
}

/// The decision on `question` under `policy`.
pub fn decide(policy: &LoadedPolicy<CedarPolicies>, question: Question) -> Decision {
    authorize(&CedarEngine, &FakeMetrics::default(), policy, question)
}

/// A question by `identity` about `action` on the site.
pub fn site(identity: &str, action: Action) -> Result<Question, InvalidValue> {
    Ok(Question {
        identity: IdentityId::parse(identity)?,
        action,
        resource: Resource::Site,
    })
}

/// A question by `identity` about changing `path`.
pub fn change(identity: &str, path: &str) -> Result<Question, InvalidValue> {
    Ok(Question {
        identity: IdentityId::parse(identity)?,
        action: Action::RepositoryChange,
        resource: Resource::Path(path.to_owned()),
    })
}

/// A question by `identity` about `action` on an item of `kind` and `status` owned by `owner`.
pub fn item(
    identity: &str,
    action: Action,
    kind: ItemKind,
    owner: &str,
    status: Status,
) -> Result<Question, InvalidValue> {
    Ok(Question {
        identity: IdentityId::parse(identity)?,
        action,
        resource: Resource::Item {
            kind,
            owner: IdentityId::parse(owner)?,
            status,
        },
    })
}
