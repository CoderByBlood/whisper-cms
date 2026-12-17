//! The conformance suite of the `PolicyEngine` port.

use application::policy::{EngineVerdict, PolicyEngine};
use std::collections::BTreeSet;

use domain::policy::{
    Action, IdentityId, IdentityKind, ItemKind, PolicySet, Question, Resource, RoleName, RuleId,
    Scope, Status,
};

use super::verdict;

/// Checks through the port only, with `set` and no Cedar files: compiling succeeds; a question
/// an enabled admin's grant allows is permitted, naming the first allowing grant's rule in byte
/// order; a question no grant allows gets no decision; and repeated evaluation gives the same
/// verdict. The first enabled admin, in name order, with at least one grant must lack at least
/// one action admins may be allowed.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold, or the missing precondition.
pub fn check(engine: &impl PolicyEngine, set: &PolicySet) -> Result<(), String> {
    let (granted, rule, denied) = granted_question(set)
        .and_then(|(granted, rule, roles)| {
            denied_question(set, &granted.identity, &roles).map(|denied| (granted, rule, denied))
        })
        .ok_or("the first enabled admin with a grant must lack at least one admin action")?;
    let compiled = engine.compile(set, &[]).map_err(|e| {
        format!("the PolicyEngine contract does not hold:\n  compiling failed: {e}")
    })?;
    let permit = engine.evaluate(&compiled, set, &granted);
    let none = engine.evaluate(&compiled, set, &denied);
    let again = engine.evaluate(&compiled, set, &granted) == permit
        && engine.evaluate(&compiled, set, &denied) == none;
    verdict(
        "PolicyEngine",
        [
            (
                matches!(&permit, EngineVerdict::Permit { .. }),
                "a question a grant allows must be permitted",
            ),
            (
                permit == EngineVerdict::Permit { rule },
                "a permit must name the first allowing grant's rule in byte order",
            ),
            (
                none == EngineVerdict::NoDecision,
                "a question no grant allows must get no decision",
            ),
            (again, "evaluating again must give the same verdict"),
        ],
    )
}

/// A question one of an enabled admin's grants allows, the rule that must decide it, and the
/// admin's roles.
fn granted_question(set: &PolicySet) -> Option<(Question, RuleId, BTreeSet<RoleName>)> {
    set.admins()
        .filter(|admin| !admin.disabled())
        .find_map(|admin| {
            let identity = IdentityId::Admin(admin.name().clone());
            let grants = set.grants_of(admin.roles());
            grants.first().map(|(role, grant)| {
                let condition = grant.condition();
                let resource = match grant.action().scope() {
                    // No grant is on a path.
                    Scope::Site | Scope::Path => Resource::Site,
                    Scope::Item => Resource::Item {
                        kind: condition.kinds.first().copied().unwrap_or(ItemKind::Post),
                        owner: identity.clone(),
                        status: condition.statuses.first().copied().unwrap_or(Status::Draft),
                    },
                };
                let question = Question {
                    identity: identity.clone(),
                    action: grant.action(),
                    resource,
                };
                // The first grant allows its own question; another may come first in byte order.
                let rule = grants
                    .iter()
                    .filter(|(_, grant)| grant.allows(&question))
                    .map(|(role, grant)| role.rule(grant))
                    .fold(role.rule(grant), std::cmp::min);
                (question, rule, admin.roles().clone())
            })
        })
}

/// A site question about an admin action none of the grants of `roles`, held by `identity`,
/// allows.
fn denied_question(
    set: &PolicySet,
    identity: &IdentityId,
    roles: &BTreeSet<RoleName>,
) -> Option<Question> {
    let grants = set.grants_of(roles);
    Action::ALL
        .into_iter()
        .filter(|action| {
            action.scope() == Scope::Site && action.allowed_kinds().contains(&IdentityKind::Admin)
        })
        .map(|action| Question {
            identity: identity.clone(),
            action,
            resource: Resource::Site,
        })
        .find(|question| grants.iter().all(|(_, grant)| !grant.allows(question)))
}

/// Checks through the port only, with `set` and no Cedar files, who may change which paths: for
/// each identity and path of `cases`, the rule that must permit it, or `None` when none may.
///
/// # Errors
///
/// A message naming each case that does not hold.
pub fn check_paths(
    engine: &impl PolicyEngine,
    set: &PolicySet,
    cases: &[(IdentityId, &str, Option<RuleId>)],
) -> Result<(), String> {
    let compiled = engine.compile(set, &[]).map_err(|e| {
        format!("the PolicyEngine contract does not hold:\n  compiling failed: {e}")
    })?;
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|(identity, path, rule)| {
            let question = Question {
                identity: identity.clone(),
                action: Action::RepositoryChange,
                resource: Resource::Path((*path).to_owned()),
            };
            let expected =
                rule.clone()
                    .map_or(EngineVerdict::NoDecision, |rule| EngineVerdict::Permit {
                        rule,
                    });
            let found = engine.evaluate(&compiled, set, &question);
            (found != expected)
                .then(|| format!("{identity} changing `{path}` must be {expected:?}: {found:?}"))
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the PolicyEngine contract does not hold:\n  {}",
            failed.join("\n  ")
        ))
    }
}
