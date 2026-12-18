//! The constitution's rules hold whatever the policy says (FR-007; SC-005).

use crate::support;

use domain::policy::{
    Action, AdminIdentity, DisplayName, IdentityName, ItemKind, Reason, Scope, Status,
};
use support::{admin, change, decide, default_set, item, load, names, set, site};

type TestResult = Result<(), String>;

/// A Cedar file that permits everything to everyone.
const PERMIT_ALL: (&str, &str) = ("all.cedar", "permit(principal, action, resource);");

#[test]
fn no_identity_is_ever_allowed_an_action_its_kind_may_not_perform() -> TestResult {
    let policy = load(default_set()?, &[PERMIT_ALL]).map_err(|e| e.to_string())?;
    for action in Action::ALL {
        for identity in ["admin:ana", "system:server", "extension:acme/seo"] {
            let question = match action.scope() {
                Scope::Site => site(identity, action),
                Scope::Path => change(identity, "site.toml"),
                Scope::Item => item(identity, action, ItemKind::Post, identity, Status::Draft),
            }
            .map_err(|e| e.to_string())?;
            let kind_allowed = action.allowed_kinds().contains(&question.identity.kind());
            let decision = decide(&policy, question);
            if kind_allowed {
                assert!(decision.allowed(), "{identity} {action}");
                assert_eq!(
                    decision.reason().rule().map(|r| r.as_str().to_owned()),
                    Some("policy/all.cedar#1".to_owned())
                );
            } else {
                assert_eq!(decision.reason(), &Reason::Forbidden, "{identity} {action}");
            }
        }
    }
    Ok(())
}

#[test]
fn unknown_and_disabled_identities_and_wrong_resources_are_denied() -> TestResult {
    let disabled = AdminIdentity::new(
        IdentityName::new("old").map_err(|e| e.to_string())?,
        DisplayName::new("Old").map_err(|e| e.to_string())?,
        names(&["administrator"]).map_err(|e| e.to_string())?,
        true,
    );
    let roles = application::policy::default_roles()
        .into_iter()
        .filter(|role| !matches!(role.name().as_str(), "server" | "extension"))
        .collect();
    let admins = vec![
        admin("ana", &["administrator"]).map_err(|e| e.to_string())?,
        disabled,
    ];
    let policy = load(set(roles, admins)?, &[PERMIT_ALL]).map_err(|e| e.to_string())?;
    let ask = |identity: &str, action| site(identity, action).map_err(|e| e.to_string());
    assert_eq!(
        decide(&policy, ask("admin:old", Action::MediaUpload)?).reason(),
        &Reason::Disabled
    );
    assert_eq!(
        decide(&policy, ask("admin:nobody", Action::MediaUpload)?).reason(),
        &Reason::UnknownIdentity
    );
    // No extension or system identity is assigned roles in this set.
    assert_eq!(
        decide(&policy, ask("extension:acme/seo", Action::ProposalSubmit)?).reason(),
        &Reason::UnknownIdentity
    );
    assert_eq!(
        decide(&policy, ask("system:server", Action::ProposalApply)?).reason(),
        &Reason::UnknownIdentity
    );
    assert_eq!(
        decide(&policy, ask("admin:ana", Action::ContentEdit)?).reason(),
        &Reason::WrongResource
    );
    let on_item = item(
        "admin:ana",
        Action::MediaUpload,
        ItemKind::Media,
        "admin:ana",
        Status::Draft,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(decide(&policy, on_item).reason(), &Reason::WrongResource);
    Ok(())
}
