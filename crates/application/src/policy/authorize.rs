//! The one authorization point (data-model.md "Decision flow"; FR-007, FR-011, FR-012).

use domain::policy::{Decision, PolicySet, Question, Reason};

use super::{EngineVerdict, LoadedPolicy, PolicyEngine};
use crate::telemetry::catalogue::POLICY_DECISIONS;
use crate::telemetry::{Label, Metrics};

/// Decides whether `question` is allowed under `policy`. The constitution's rules come first and
/// hold whatever any policy says: an unknown identity, a disabled admin, a kind of identity the
/// action is never allowed to, and a resource that does not suit the action are denied without
/// asking `engine`. Otherwise `engine` decides: allowed only when a rule permits it and none
/// forbids it.
///
/// Counts the decision in `whisper.policy.decisions` and emits a `debug` event with the
/// identity, action, outcome, deciding rule, and policy fingerprint; display names never appear.
pub fn authorize<E: PolicyEngine>(
    engine: &E,
    metrics: &impl Metrics,
    policy: &LoadedPolicy<E::Compiled>,
    question: Question,
) -> Decision {
    let reason = constitution(&policy.set, &question).unwrap_or_else(|| {
        engine_reason(engine.evaluate(&policy.compiled, &policy.set, &question))
    });
    let decision = Decision::new(question, reason, policy.fingerprint);
    let (outcome, reason) = labels(&decision);
    metrics.add(
        &POLICY_DECISIONS,
        1,
        &[Label::new("outcome", outcome), Label::new("reason", reason)],
    );
    trace(&decision);
    decision
}

/// The reason to deny `question` before asking the engine, if any (research R5).
fn constitution(set: &PolicySet, question: &Question) -> Option<Reason> {
    match set.identity(&question.identity) {
        None => Some(Reason::UnknownIdentity),
        Some(member) if member.disabled => Some(Reason::Disabled),
        Some(_)
            if !question
                .action
                .allowed_kinds()
                .contains(&question.identity.kind()) =>
        {
            Some(Reason::Forbidden)
        }
        Some(_) if question.resource.scope() != question.action.scope() => {
            Some(Reason::WrongResource)
        }
        Some(_) => None,
    }
}

/// The reason for the engine's verdict.
fn engine_reason(verdict: EngineVerdict) -> Reason {
    match verdict {
        EngineVerdict::Permit { rule } => Reason::Granted { rule },
        EngineVerdict::Forbid { rule } => Reason::ForbiddenByPolicy { rule },
        EngineVerdict::NoDecision => Reason::NotGranted,
    }
}

/// The `outcome` and `reason` labels of `decision`.
fn labels(decision: &Decision) -> (&'static str, &'static str) {
    let outcome = if decision.allowed() { "allow" } else { "deny" };
    (outcome, decision.reason().as_str())
}

/// The `debug` event for `decision`.
fn trace(decision: &Decision) {
    let question = decision.question();
    let (outcome, reason) = labels(decision);
    tracing::debug!(
        identity = %question.identity,
        action = question.action.as_str(),
        outcome,
        reason,
        rule = decision.reason().rule().map_or("-", |r| r.as_str()),
        policy = %decision.policy(),
        "policy decision"
    );
}
