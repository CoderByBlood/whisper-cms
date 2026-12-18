//! `CedarEngine` honors the `PolicyEngine` contract.

use crate::support;

use adapter_policy::CedarEngine;
use application::policy::default_roles;
use support::{admin, set};

#[test]
fn cedar_engine_conforms() -> Result<(), String> {
    // The suite asks about the first enabled admin in name order: an author.
    let admins = vec![
        admin("aaron", &["author"]).map_err(|e| e.to_string())?,
        admin("zed", &["administrator"]).map_err(|e| e.to_string())?,
    ];
    testkit::conformance::policy_engine::check(&CedarEngine, &set(default_roles(), admins)?)
}
