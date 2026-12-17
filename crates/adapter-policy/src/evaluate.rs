//! Answering questions with Cedar's authorizer (research R6).

use std::borrow::Cow;
use std::collections::BTreeSet;

use application::policy::EngineVerdict;
use cedar_policy::{
    Authorizer, Context, Decision, Entities, PolicySet, Request, Response, RestrictedExpression,
};
use domain::policy::{IdentityId, PolicySet as Policies, Question, Resource, RoleName, RuleId};

use crate::compile::{CedarPolicies, Slices, slices};

/// The verdict on `question`: a satisfied `forbid` of the owner's decides; otherwise the first
/// satisfied `permit` in byte order of its rule identifier; otherwise nothing.
pub fn evaluate(compiled: &CedarPolicies, set: &Policies, question: &Question) -> EngineVerdict {
    let names = &compiled.names;
    let roles = set
        .identity(&question.identity)
        .map_or_else(BTreeSet::new, |member| member.roles);
    let generated: Cow<'_, Slices> = compiled.by_roles.get(&roles).map_or_else(
        || Cow::Owned(slices(&compiled.generated, set, &roles)),
        Cow::Borrowed,
    );
    let entities = entities(compiled, &question.identity, &roles);
    let request = names
        .action(question.action)
        .zip(context(&question.resource))
        .and_then(|(action, context)| {
            Request::new(
                names.principal(&question.identity),
                action.clone(),
                names.site().clone(),
                context,
                None,
            )
            .ok()
        });
    let empty = PolicySet::new();
    let owned_policies = compiled.owned.get(&question.action).unwrap_or(&empty);
    let generated_policies = generated.get(&question.action).unwrap_or(&empty);
    request.map_or(EngineVerdict::NoDecision, |request| {
        let authorizer = Authorizer::new();
        let owned = authorizer.is_authorized(&request, owned_policies, &entities);
        let forbidden = (owned.decision() == Decision::Deny)
            .then(|| first(&owned))
            .flatten();
        forbidden.map_or_else(
            || {
                let granted = authorizer.is_authorized(&request, generated_policies, &entities);
                first(&owned)
                    .into_iter()
                    .chain(first(&granted))
                    .min()
                    .map_or(EngineVerdict::NoDecision, |rule| EngineVerdict::Permit {
                        rule,
                    })
            },
            |rule| EngineVerdict::Forbid { rule },
        )
    })
}

/// The first policy, in byte order of its identifier, that decided `response`.
fn first(response: &Response) -> Option<RuleId> {
    response
        .diagnostics()
        .reason()
        .map(AsRef::<str>::as_ref)
        .min()
        .map(RuleId::new)
}

/// The entities a question by `identity`, holding `roles`, is evaluated with: those compiled,
/// or, for an extension, the roles and the extension itself, since extensions are not listed one
/// by one.
fn entities<'a>(
    compiled: &'a CedarPolicies,
    identity: &IdentityId,
    roles: &BTreeSet<RoleName>,
) -> Cow<'a, Entities> {
    match identity {
        IdentityId::Extension(_) => {
            let entity = compiled.names.identity(identity, roles.iter());
            let all = compiled.roles.iter().cloned().chain(entity);
            Cow::Owned(
                Entities::from_entities(all, None)
                    .ok()
                    .unwrap_or_else(Entities::empty),
            )
        }
        IdentityId::Admin(_) | IdentityId::System(_) => Cow::Borrowed(&compiled.entities),
    }
}

/// The request context of `resource`: the item, for an item, and the path, for a path.
fn context(resource: &Resource) -> Option<Context> {
    match resource {
        Resource::Site => Some(Context::empty()),
        Resource::Path(path) => Context::from_pairs([(
            "path".to_owned(),
            RestrictedExpression::new_string(path.clone()),
        )])
        .ok(),
        Resource::Item {
            kind,
            owner,
            status,
        } => RestrictedExpression::new_record([
            (
                "kind".to_owned(),
                RestrictedExpression::new_string(kind.as_str().to_owned()),
            ),
            (
                "owner".to_owned(),
                RestrictedExpression::new_string(owner.to_string()),
            ),
            (
                "status".to_owned(),
                RestrictedExpression::new_string(status.as_str().to_owned()),
            ),
        ])
        .ok()
        .and_then(|item| Context::from_pairs([("item".to_owned(), item)]).ok()),
    }
}
