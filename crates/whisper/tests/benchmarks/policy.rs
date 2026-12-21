//! Policy decisions: with the default roles, an admin asks to do what their role grants, and what
//! it does not.

use std::time::Duration;

use adapter_policy::CedarEngine;
use application::policy::{LoadedPolicy, PolicyEngine, authorize, default_roles, default_signers};
use domain::policy::{
    Action, AdminIdentity, DisplayName, IdentityId, IdentityName, PolicySet, Question, Resource,
    RoleName,
};

use crate::{Benchmark, Discarded, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "policy/allowed",
        rounds: 4_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| decisions("ana", true, rounds),
    },
    Benchmark {
        name: "policy/denied",
        rounds: 6_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| decisions("bo", false, rounds),
    },
];

/// The default roles, with `ana`, an administrator, and `bo`, an author.
pub fn policy() -> Result<PolicySet, String> {
    let admins = [("ana", "administrator"), ("bo", "author")]
        .into_iter()
        .map(|(name, role)| {
            let roles = std::iter::once(RoleName::new(role)).collect::<Result<_, _>>()?;
            let shown = DisplayName::new(format!("Person {name}"))?;
            Ok(AdminIdentity::new(
                IdentityName::new(name)?,
                shown,
                roles,
                false,
            ))
        })
        .collect::<Result<_, domain::configuration::InvalidValue>>()
        .map_err(text)?;
    let (systems, extensions) = Default::default();
    PolicySet::new(
        default_roles(),
        admins,
        systems,
        extensions,
        default_signers(),
    )
    .map_err(text)
}

/// Asks whether `name` may change the policy, which must be `allowed`.
fn decisions(name: &str, allowed: bool, rounds: u32) -> Result<Duration, String> {
    let set = policy()?;
    let compiled = CedarEngine.compile(&set, &[]).map_err(text)?;
    let policy = LoadedPolicy {
        fingerprint: set.fingerprint(&CedarEngine.canonical(&compiled)),
        set,
        compiled,
        files: Vec::new(),
    };
    let question = Question {
        identity: IdentityId::parse(&format!("admin:{name}")).map_err(text)?,
        action: Action::PolicyChange,
        resource: Resource::Site,
    };
    timed(rounds, |_| {
        let decision = authorize(&CedarEngine, &Discarded, &policy, question.clone());
        expect(decision.allowed() == allowed, &decision)
    })
}
