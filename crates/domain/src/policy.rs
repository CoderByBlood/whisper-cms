//! Identities, the action catalogue, roles, policy sets, and decisions as checked values
//! (Principles V, IX, X; specs/005-policy-engine/data-model.md).
//!
//! Every type here is built only through a constructor that checks its rules. Constructors fail
//! with [`InvalidValue`](crate::configuration::InvalidValue), which names the broken rule and
//! never contains a display name. Evaluation itself is a port of the application circle; this
//! module holds what a policy means and the rules the constitution places on every policy.

mod action;
mod decision;
mod fingerprint;
mod grants;
mod identity;
mod key;
mod publisher;
mod role;
mod set;
mod signer;

pub use action::{Action, ItemKind, Scope, Status};
pub use decision::{Decision, Question, Reason, Resource, RuleId};
pub use fingerprint::PolicyFingerprint;
pub use grants::Grants;
pub use identity::{
    DisplayName, ExtensionId, IdentityId, IdentityKind, IdentityName, RoleName, SystemIdentity,
};
pub use key::{KeyFingerprint, SigningKey};
pub use publisher::Publisher;
pub use role::{AdminIdentity, Condition, Grant, Role};
pub use set::{ExtensionSelector, Member, PolicySet};
pub use signer::{PathPattern, SignerRule};

/// The schema version of policy files this release reads and writes.
pub const POLICY_SCHEMA: u32 = 1;

/// The file roles come from when none is named: `policy/roles.toml`, as `whisper init` writes it.
pub const DEFAULT_ROLES_FILE: &str = "policy/roles.toml";
