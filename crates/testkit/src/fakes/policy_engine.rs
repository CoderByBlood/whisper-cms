//! The fake of the `PolicyEngine` port: evaluates grants directly, for use-case tests.

use application::configuration::{Invalid, Problem};
use application::policy::{CedarSource, EngineVerdict, PolicyEngine};
use domain::policy::{Action, PolicySet, Question, RuleId};

/// Evaluates the grants of a policy set with [`Grant::allows`](domain::policy::Grant::allows),
/// naming rules as `Role::rule` does. Cedar sources are not interpreted: their texts are the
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
            .min()
            .map_or(EngineVerdict::NoDecision, |rule| EngineVerdict::Permit {
                rule,
            })
    }
}
