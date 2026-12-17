//! The fake of the `PolicyEngine` port: evaluates grants directly, for use-case tests.

use std::collections::BTreeSet;

use application::configuration::{Invalid, Problem};
use application::policy::{CedarSource, EngineVerdict, PolicyEngine};
use domain::policy::{
    Action, IdentityId, PolicySet, Question, Resource, RoleName, RuleId, SignerRule,
};

/// Evaluates the grants of a policy set with [`Grant::allows`](domain::policy::Grant::allows),
/// and its signer rules by matching their patterns, naming rules as `Role::rule` and
/// `SignerRule::rule` do. Cedar sources are not interpreted: their texts are the
/// canonical forms. It can be told to forbid an action, as a Cedar `forbid` rule would, and to
/// reject compilation.
#[derive(Clone, Debug, Default)]
pub struct FakePolicyEngine {
    forbid: Option<(Action, RuleId)>,
    reject: Option<Problem>,
}

impl FakePolicyEngine {
    /// A fake that forbids `action` to everyone, naming `rule`.
    #[must_use]
    pub fn forbidding(mut self, action: Action, rule: &str) -> Self {
        self.forbid = Some((action, RuleId::new(rule)));
        self
    }

    /// A fake whose `compile` fails with `problem`.
    #[must_use]
    pub fn rejecting(mut self, problem: Problem) -> Self {
        self.reject = Some(problem);
        self
    }
}

impl PolicyEngine for FakePolicyEngine {
    type Compiled = Vec<String>;

    fn compile(&self, _set: &PolicySet, cedar: &[CedarSource]) -> Result<Vec<String>, Invalid> {
        self.reject.clone().map_or_else(
            || Ok(cedar.iter().map(|source| source.text.clone()).collect()),
            |problem| Err(Invalid::one(problem)),
        )
    }

    fn canonical(&self, compiled: &Vec<String>) -> Vec<String> {
        compiled.clone()
    }

    fn evaluate(
        &self,
        _compiled: &Vec<String>,
        set: &PolicySet,
        question: &Question,
    ) -> EngineVerdict {
        if let Some((_, rule)) = self.forbid.as_ref().filter(|(a, _)| *a == question.action) {
            return EngineVerdict::Forbid { rule: rule.clone() };
        }
        let roles = set
            .identity(&question.identity)
            .map_or_else(Default::default, |member| member.roles);
        set.grants_of(&roles)
            .into_iter()
            .filter(|(_, grant)| grant.allows(question))
            .map(|(role, grant)| role.rule(grant))
            .chain(
                set.signer_rules()
                    .iter()
                    .filter(|rule| permits(rule, set, &roles, question))
                    .map(SignerRule::rule),
            )
            .min()
            .map_or(EngineVerdict::NoDecision, |rule| EngineVerdict::Permit {
                rule,
            })
    }
}

/// Whether `rule` lets the identity of `question`, holding `roles`, change its path.
fn permits(
    rule: &SignerRule,
    set: &PolicySet,
    roles: &BTreeSet<RoleName>,
    question: &Question,
) -> bool {
    let named = matches!(&question.identity, IdentityId::Admin(name) if rule.admins().contains(name))
        || !rule.roles().is_disjoint(&with_included(set, roles));
    let matched = matches!(&question.resource, Resource::Path(path)
        if rule.paths().iter().any(|pattern| matches(pattern.as_str(), path)));
    named && matched
}

/// `roles` and every role they include, directly or not.
fn with_included(set: &PolicySet, roles: &BTreeSet<RoleName>) -> BTreeSet<RoleName> {
    let mut all = BTreeSet::new();
    let mut pending: Vec<RoleName> = roles.iter().cloned().collect();
    while let Some(role) = pending.pop() {
        if all.insert(role.clone()) {
            pending.extend(
                set.role(&role)
                    .into_iter()
                    .flat_map(|role| role.includes().iter().cloned()),
            );
        }
    }
    all
}

/// Whether `path` matches `pattern`, in which `*` matches any characters.
fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == path,
        Some((start, rest)) => path.strip_prefix(start).is_some_and(|tail| {
            tail.char_indices()
                .map(|(index, _)| index)
                .chain([tail.len()])
                .any(|index| tail.get(index..).is_some_and(|tail| matches(rest, tail)))
        }),
    }
}
