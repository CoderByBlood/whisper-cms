//! Contract tests of `authorize` with the fakes (data-model.md "Decision flow"; research R5;
//! FR-007, FR-011, FR-012).

use crate::support;

use application::policy::{LoadedPolicy, authorize};
use domain::policy::{
    Action, Decision, IdentityId, IdentityKind, ItemKind, Question, Reason, Resource, RuleId,
    Scope, Status,
};
use support::policy_set;
use testkit::fakes::{FakeMetrics, FakePolicyEngine};

fn policy(cedar: &[&str]) -> Result<LoadedPolicy<Vec<String>>, String> {
    let set = policy_set()?;
    let cedar: Vec<String> = cedar.iter().map(|c| (*c).to_owned()).collect();
    Ok(LoadedPolicy {
        fingerprint: set.fingerprint(&cedar),
        compiled: cedar,
        set,
        files: Vec::new(),
    })
}

/// A question by `who` about `action`, on the site or on a post `who` owns, as the action needs.
fn question(who: &str, action: Action) -> Result<Question, String> {
    let identity = IdentityId::parse(who).map_err(|e| e.to_string())?;
    let resource = match action.scope() {
        Scope::Site => Resource::Site,
        Scope::Path => Resource::Path("site.toml".to_owned()),
        Scope::Item => Resource::Item {
            kind: ItemKind::Post,
            owner: identity.clone(),
            status: Status::Draft,
        },
    };
    Ok(Question {
        identity,
        action,
        resource,
    })
}

fn decide(
    engine: &FakePolicyEngine,
    question: Question,
) -> Result<(Decision, FakeMetrics), String> {
    let metrics = FakeMetrics::default();
    let decision = authorize(engine, &metrics, &policy(&[])?, question);
    Ok((decision, metrics))
}

#[test]
fn a_granted_question_is_allowed_and_names_its_rule_and_policy() {
    let q = question("admin:bo", Action::ContentPublish).unwrap();
    let (decision, metrics) = decide(&FakePolicyEngine::default(), q.clone()).unwrap();
    assert!(decision.allowed());
    assert_eq!(decision.question(), &q);
    assert_eq!(
        decision.reason(),
        &Reason::Granted {
            rule: RuleId::new("policy/roles.toml#author:content.publish[own,kinds=post]")
        }
    );
    assert_eq!(decision.policy(), policy(&[]).unwrap().fingerprint);
    let recorded = metrics.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].name, "whisper.policy.decisions");
    assert_eq!(recorded[0].value, 1.0);
    assert_eq!(
        recorded[0].labels,
        [("outcome", "allow"), ("reason", "granted")]
    );
}

#[test]
fn each_constitutional_rule_denies_before_the_engine_is_asked() {
    let engine = FakePolicyEngine::default();
    let cases = [
        (
            question("admin:nobody", Action::MediaUpload).unwrap(),
            Reason::UnknownIdentity,
        ),
        (
            question("admin:old", Action::MediaUpload).unwrap(),
            Reason::Disabled,
        ),
        (
            question("admin:ana", Action::ProposalSubmit).unwrap(),
            Reason::Forbidden,
        ),
        (
            question("admin:ana", Action::ProposalApply).unwrap(),
            Reason::Forbidden,
        ),
        (
            question("system:server", Action::PolicyChange).unwrap(),
            Reason::Forbidden,
        ),
        (
            question("extension:acme/seo", Action::ContentEdit).unwrap(),
            Reason::Forbidden,
        ),
    ];
    for (q, reason) in cases {
        let (decision, metrics) = decide(&engine, q.clone()).unwrap();
        assert!(!decision.allowed(), "{q:?}");
        assert_eq!(decision.reason(), &reason, "{q:?}");
        assert_eq!(
            metrics.recorded()[0].labels,
            [("outcome", "deny"), ("reason", reason.as_str())]
        );
    }
}

#[test]
fn every_extension_may_submit_proposals() {
    let (decision, _) = decide(
        &FakePolicyEngine::default(),
        question("extension:acme/seo", Action::ProposalSubmit).unwrap(),
    )
    .unwrap();
    assert!(decision.allowed());
}

#[test]
fn every_kind_is_forbidden_every_action_it_may_never_perform() {
    let engine = FakePolicyEngine::default();
    let who = [
        (IdentityKind::Admin, "admin:ana"),
        (IdentityKind::System, "system:server"),
        (IdentityKind::Extension, "extension:acme/seo"),
    ];
    for action in Action::ALL {
        for (kind, identity) in who {
            let (decision, _) = decide(&engine, question(identity, action).unwrap()).unwrap();
            if action.allowed_kinds().contains(&kind) {
                assert_ne!(decision.reason(), &Reason::Forbidden, "{identity} {action}");
            } else {
                assert_eq!(decision.reason(), &Reason::Forbidden, "{identity} {action}");
            }
        }
    }
}

#[test]
fn a_resource_that_does_not_suit_the_action_is_denied() {
    let engine = FakePolicyEngine::default();
    let mut on_site = question("admin:ana", Action::ContentEdit).unwrap();
    on_site.resource = Resource::Site;
    assert_eq!(
        decide(&engine, on_site).unwrap().0.reason(),
        &Reason::WrongResource
    );
    let mut on_item = question("admin:ana", Action::ContentEdit).unwrap();
    on_item.action = Action::PolicyChange;
    assert_eq!(
        decide(&engine, on_item).unwrap().0.reason(),
        &Reason::WrongResource
    );
}

#[test]
fn the_engine_decides_the_rest() {
    let (decision, metrics) = decide(
        &FakePolicyEngine::default(),
        question("admin:bo", Action::PolicyChange).unwrap(),
    )
    .unwrap();
    assert_eq!(decision.reason(), &Reason::NotGranted);
    assert_eq!(
        metrics.recorded()[0].labels,
        [("outcome", "deny"), ("reason", "not-granted")]
    );
    let forbidding = FakePolicyEngine::default().forbidding(Action::MediaUpload, "no-uploads");
    let (decision, metrics) = decide(
        &forbidding,
        question("admin:ana", Action::MediaUpload).unwrap(),
    )
    .unwrap();
    assert_eq!(
        decision.reason(),
        &Reason::ForbiddenByPolicy {
            rule: RuleId::new("no-uploads")
        }
    );
    assert_eq!(
        metrics.recorded()[0].labels,
        [("outcome", "deny"), ("reason", "forbidden-by-policy")]
    );
}
