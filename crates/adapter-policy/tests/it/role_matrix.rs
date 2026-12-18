//! The default roles decide like their WordPress namesakes (research R8; SC-001).

use crate::support;

use domain::policy::{Action, ItemKind, Reason, Scope, Status};
use support::{change, decide, default_set, item, load, site};

/// The admin roles, in order of what they include.
const ROLES: [&str; 4] = ["contributor", "author", "editor", "administrator"];

/// Whether `role` may perform `action` on an item of `kind` and `status` that it owns (`own`)
/// or not: research R8.
fn expected(role: &str, action: Action, own: bool, kind: ItemKind, status: Status) -> bool {
    let rank = ROLES.iter().position(|r| *r == role).unwrap_or(0);
    let post = kind == ItemKind::Post;
    let content = kind != ItemKind::Media;
    let contributor = match action {
        Action::ContentCreate => own && post,
        Action::ContentEdit | Action::ContentDelete => own && post && status == Status::Draft,
        _ => false,
    };
    let author = match action {
        Action::ContentCreate
        | Action::ContentEdit
        | Action::ContentPublish
        | Action::ContentUnpublish
        | Action::ContentDelete => own && post,
        Action::MediaUpload => true,
        Action::MediaDelete => own && kind == ItemKind::Media,
        _ => false,
    };
    let editor = match action {
        Action::ContentCreate
        | Action::ContentEdit
        | Action::ContentPublish
        | Action::ContentUnpublish
        | Action::ContentDelete => content,
        Action::MediaDelete | Action::TaxonomyManage | Action::ProposalDecide => true,
        _ => false,
    };
    let administrator = matches!(
        action,
        Action::ConfigurationChange
            | Action::ExtensionManage
            | Action::IdentityManage
            | Action::PolicyChange
            | Action::RepositoryChange
    );
    [contributor, author, editor, administrator]
        .into_iter()
        .take(rank + 1)
        .any(|allowed| allowed)
}

#[test]
fn every_default_role_decides_as_research_r8_says() -> Result<(), String> {
    let policy = load(default_set()?, &[]).map_err(|e| e.to_string())?;
    let mut checked = 0;
    for role in ROLES {
        let me = format!("admin:{role}");
        for action in Action::ALL {
            let questions = match action.scope() {
                Scope::Site => vec![(site(&me, action), true, ItemKind::Post, Status::Draft)],
                Scope::Path => {
                    vec![(change(&me, "a/b.md"), true, ItemKind::Post, Status::Draft)]
                }
                Scope::Item => {
                    let mut questions = Vec::new();
                    for kind in ItemKind::ALL {
                        for status in Status::ALL {
                            for (owner, own) in [(me.as_str(), true), ("admin:ana", false)] {
                                questions.push((
                                    item(&me, action, kind, owner, status),
                                    own,
                                    kind,
                                    status,
                                ));
                            }
                        }
                    }
                    questions
                }
            };
            for (question, own, kind, status) in questions {
                let question = question.map_err(|e| e.to_string())?;
                let decision = decide(&policy, question.clone());
                let allowed_kind = action.allowed_kinds().contains(&question.identity.kind());
                let want = allowed_kind && expected(role, action, own, kind, status);
                assert_eq!(
                    decision.allowed(),
                    want,
                    "{role} {action} own={own} {kind} {status}"
                );
                match decision.reason() {
                    Reason::Granted { rule } => {
                        let file = if action.scope() == Scope::Path {
                            "policy/signers.toml#"
                        } else {
                            "policy/roles.toml#"
                        };
                        assert!(rule.as_str().starts_with(file), "{rule}");
                    }
                    Reason::Forbidden => assert!(!allowed_kind),
                    reason => assert_eq!(reason, &Reason::NotGranted, "{role} {action}"),
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 500, "{checked}");
    Ok(())
}

#[test]
fn the_server_and_extensions_hold_only_their_actions() -> Result<(), String> {
    let policy = load(default_set()?, &[]).map_err(|e| e.to_string())?;
    for action in Action::ALL {
        let server = decide(
            &policy,
            site("system:server", action).map_err(|e| e.to_string())?,
        );
        let extension = decide(
            &policy,
            site("extension:acme/seo", action).map_err(|e| e.to_string())?,
        );
        let scope_site = action.scope() == Scope::Site;
        assert_eq!(
            server.allowed(),
            scope_site && matches!(action, Action::ProposalRecord | Action::ProposalApply),
            "server {action}"
        );
        assert_eq!(
            extension.allowed(),
            action == Action::ProposalSubmit,
            "extension {action}"
        );
    }
    Ok(())
}
