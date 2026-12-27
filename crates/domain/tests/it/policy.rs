//! Contract tests for `domain::policy` (contracts/library-api.md; data-model.md "Domain types").

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::InvalidValue;
use domain::extension::Capability;
use domain::media::MediaHosts;
use domain::policy::{
    Action, AdminIdentity, Condition, DEFAULT_ROLES_FILE, Decision, DisplayName, ExtensionId,
    ExtensionSelector, Grant, Grants, IdentityId, IdentityKind, IdentityName, ItemKind, Member,
    POLICY_SCHEMA, PathPattern, PolicySet, Publisher, Question, Reason, Resource, Role, RoleName,
    RuleId, Scope, SignerRule, SigningKey, Status, SystemIdentity,
};
use domain::proposal::ScriptSources;
use domain::service::{ServiceGrant, ServiceGrants, ServiceHost};

type TestResult = Result<(), InvalidValue>;

fn role_name(name: &str) -> Result<RoleName, InvalidValue> {
    RoleName::new(name)
}

fn names(names: &[&str]) -> Result<BTreeSet<RoleName>, InvalidValue> {
    names.iter().map(|n| RoleName::new(*n)).collect()
}

fn grant(action: Action) -> Result<Grant, InvalidValue> {
    Grant::new(action, Condition::default())
}

fn role(name: &str, includes: &[&str], actions: &[Action]) -> Result<Role, InvalidValue> {
    Ok(Role::new(
        role_name(name)?,
        None,
        names(includes)?,
        actions
            .iter()
            .map(|a| grant(*a))
            .collect::<Result<Vec<_>, _>>()?,
    ))
}

fn admin(name: &str, roles: &[&str], disabled: bool) -> Result<AdminIdentity, InvalidValue> {
    Ok(AdminIdentity::new(
        IdentityName::new(name)?,
        DisplayName::new("Secret Person")?,
        names(roles)?,
        disabled,
    ))
}

fn set(
    roles: Vec<Role>,
    admins: Vec<AdminIdentity>,
    systems: &[(SystemIdentity, &[&str])],
    extensions: &[(ExtensionSelector, &[&str])],
) -> Result<Result<PolicySet, Vec<InvalidValue>>, InvalidValue> {
    let systems = systems
        .iter()
        .map(|(s, r)| Ok((*s, names(r)?)))
        .collect::<Result<BTreeMap<_, _>, InvalidValue>>()?;
    let extensions = extensions
        .iter()
        .map(|(e, r)| Ok((e.clone(), names(r)?)))
        .collect::<Result<BTreeMap<_, _>, InvalidValue>>()?;
    Ok(PolicySet::new(
        roles,
        admins,
        systems,
        extensions,
        Vec::new(),
    ))
}

/// A valid set: an administrator, a writer included by an editor, the server, and extensions.
fn valid_set() -> Result<PolicySet, InvalidValue> {
    let roles = vec![
        role("administrator", &["editor"], &[Action::PolicyChange])?,
        role("editor", &["writer"], &[Action::TaxonomyManage])?,
        role("writer", &[], &[Action::MediaUpload])?,
        role(
            "server",
            &[],
            &[Action::ProposalRecord, Action::ProposalApply],
        )?,
        role("extension", &[], &[Action::ProposalSubmit])?,
    ];
    let admins = vec![
        admin("ana", &["administrator"], false)?,
        admin("bo", &["writer"], true)?,
    ];
    set(
        roles,
        admins,
        &[(SystemIdentity::Server, &["server"])],
        &[(ExtensionSelector::All, &["extension"])],
    )?
    .map_err(|errors| errors.into_iter().next().unwrap_or(InvalidValue::Empty))
}

fn errors_of(result: Result<PolicySet, Vec<InvalidValue>>) -> Vec<InvalidValue> {
    result.err().unwrap_or_default()
}

#[test]
fn identity_and_role_names_follow_the_identifier_rule() -> TestResult {
    for valid in ["ana", "a", "9lives", "ana.b-c_d", &"a".repeat(64)] {
        assert_eq!(IdentityName::new(valid)?.as_str(), valid);
        assert_eq!(RoleName::new(valid)?.to_string(), valid);
    }
    assert_eq!(IdentityName::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        RoleName::new("a".repeat(65)),
        Err(InvalidValue::TooLong { max: 64, found: 65 })
    );
    for invalid in ["Ana", "-ana", ".ana", "_a", "a b", "a/b", "a:b", "é"] {
        let error = IdentityName::new(invalid).err();
        assert!(
            matches!(error, Some(InvalidValue::Malformed { .. })),
            "{invalid}"
        );
        assert!(RoleName::new(invalid).is_err(), "{invalid}");
    }
    Ok(())
}

#[test]
fn extension_ids_are_publisher_and_name() -> TestResult {
    let id = ExtensionId::parse("acme/seo")?;
    assert_eq!(id.publisher().as_str(), "acme");
    assert_eq!(id.name().as_str(), "seo");
    assert_eq!(id.to_string(), "acme/seo");
    for invalid in ["acme", "acme/seo/x", "/seo", "acme/", "Acme/seo"] {
        assert!(ExtensionId::parse(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        ExtensionId::parse("acme"),
        Err(InvalidValue::Malformed {
            reason: "must be `publisher/name`"
        })
    );
    Ok(())
}

#[test]
fn identities_parse_and_display_as_kind_and_name() -> TestResult {
    for (text, kind) in [
        ("admin:ana", IdentityKind::Admin),
        ("system:server", IdentityKind::System),
        ("extension:acme/seo", IdentityKind::Extension),
    ] {
        let id = IdentityId::parse(text)?;
        assert_eq!(id.kind(), kind);
        assert_eq!(id.to_string(), text);
        assert!(text.starts_with(kind.as_str()));
        assert_eq!(kind.to_string(), kind.as_str());
    }
    assert_eq!(IdentityKind::ALL.len(), 3);
    for invalid in ["ana", "user:ana", "admin", ":ana"] {
        assert_eq!(IdentityId::parse(invalid), Err(InvalidValue::NotAnIdentity));
    }
    assert_eq!(
        IdentityId::parse("system:cron"),
        Err(InvalidValue::UnknownSystemIdentity)
    );
    assert!(IdentityId::parse("admin:Ana").is_err());
    assert!(IdentityId::parse("extension:acme").is_err());
    Ok(())
}

#[test]
fn system_identities_are_a_fixed_set() -> TestResult {
    assert_eq!(SystemIdentity::parse("server")?, SystemIdentity::Server);
    assert_eq!(SystemIdentity::Server.to_string(), "server");
    assert_eq!(SystemIdentity::ALL, [SystemIdentity::Server]);
    let error = SystemIdentity::parse("cron").err();
    assert_eq!(error, Some(InvalidValue::UnknownSystemIdentity));
    assert!(
        error
            .map(|e| e.to_string())
            .is_some_and(|m| m.contains("`server`"))
    );
    Ok(())
}

#[test]
fn display_names_are_checked_and_never_shown_by_debug() -> TestResult {
    let name = DisplayName::new("Ana Example")?;
    assert_eq!(name.as_str(), "Ana Example");
    assert_eq!(format!("{name:?}"), "DisplayName(..)");
    assert_eq!(DisplayName::new(""), Err(InvalidValue::Empty));
    assert_eq!(
        DisplayName::new(" Ana"),
        Err(InvalidValue::SurroundingWhitespace)
    );
    assert_eq!(
        DisplayName::new("A\nB"),
        Err(InvalidValue::ControlCharacter)
    );
    assert_eq!(
        DisplayName::new("a".repeat(201)),
        Err(InvalidValue::TooLong {
            max: 200,
            found: 201
        })
    );
    assert!(DisplayName::new("a".repeat(200)).is_ok());
    let admin = admin("ana", &["writer"], false)?;
    assert!(!format!("{admin:?}").contains("Secret Person"));
    Ok(())
}

#[test]
fn the_action_catalogue_matches_research_r8() {
    let expected = [
        ("content.create", Scope::Item, IdentityKind::Admin),
        ("content.edit", Scope::Item, IdentityKind::Admin),
        ("content.publish", Scope::Item, IdentityKind::Admin),
        ("content.unpublish", Scope::Item, IdentityKind::Admin),
        ("content.delete", Scope::Item, IdentityKind::Admin),
        ("media.upload", Scope::Site, IdentityKind::Admin),
        ("media.delete", Scope::Item, IdentityKind::Admin),
        ("taxonomy.manage", Scope::Site, IdentityKind::Admin),
        ("proposal.decide", Scope::Site, IdentityKind::Admin),
        ("configuration.change", Scope::Site, IdentityKind::Admin),
        ("extension.manage", Scope::Site, IdentityKind::Admin),
        ("identity.manage", Scope::Site, IdentityKind::Admin),
        ("policy.change", Scope::Site, IdentityKind::Admin),
        ("repository.change", Scope::Path, IdentityKind::Admin),
        ("proposal.submit", Scope::Site, IdentityKind::Extension),
        ("proposal.record", Scope::Site, IdentityKind::System),
        ("proposal.apply", Scope::Site, IdentityKind::System),
    ];
    assert_eq!(Action::ALL.len(), expected.len());
    for (action, (name, scope, kind)) in Action::ALL.into_iter().zip(expected) {
        assert_eq!(action.as_str(), name);
        assert_eq!(action.to_string(), name);
        assert_eq!(Action::parse(name), Some(action));
        assert_eq!(action.scope(), scope, "{name}");
        assert_eq!(action.allowed_kinds(), [kind], "{name}");
        assert!(action.description().ends_with('.'), "{name}");
    }
    assert_eq!(Action::parse("content.publsh"), None);
}

#[test]
fn item_kinds_and_statuses_parse_their_names() {
    for kind in ItemKind::ALL {
        assert_eq!(ItemKind::parse(kind.as_str()), Some(kind));
        assert_eq!(kind.to_string(), kind.as_str());
    }
    for status in Status::ALL {
        assert_eq!(Status::parse(status.as_str()), Some(status));
        assert_eq!(status.to_string(), status.as_str());
    }
    assert_eq!(
        ItemKind::ALL.map(ItemKind::as_str),
        ["post", "page", "media"]
    );
    assert_eq!(
        Status::ALL.map(Status::as_str),
        ["draft", "scheduled", "published", "private"]
    );
    assert_eq!(ItemKind::parse("posts"), None);
    assert_eq!(Status::parse("live"), None);
}

#[test]
fn conditions_apply_only_to_item_actions() -> TestResult {
    let own = Condition {
        own: true,
        ..Condition::default()
    };
    assert!(Condition::default().is_any());
    assert!(!own.is_any());
    assert_eq!(
        Grant::new(Action::PolicyChange, own.clone()),
        Err(InvalidValue::ConditionOnSiteAction)
    );
    let grant = Grant::new(Action::ContentEdit, own.clone())?;
    assert_eq!(grant.action(), Action::ContentEdit);
    assert_eq!(grant.condition(), &own);
    Ok(())
}

#[test]
fn grants_allow_questions_that_meet_their_condition() -> TestResult {
    let ana = IdentityId::parse("admin:ana")?;
    let bo = IdentityId::parse("admin:bo")?;
    let item = |owner: &IdentityId, kind, status| Resource::Item {
        kind,
        owner: owner.clone(),
        status,
    };
    let ask = |action, resource| Question {
        identity: ana.clone(),
        action,
        resource,
    };
    let limited = Grant::new(
        Action::ContentEdit,
        Condition {
            own: true,
            kinds: BTreeSet::from([ItemKind::Post]),
            statuses: BTreeSet::from([Status::Draft]),
        },
    )?;
    assert!(limited.allows(&ask(
        Action::ContentEdit,
        item(&ana, ItemKind::Post, Status::Draft)
    )));
    for denied in [
        item(&bo, ItemKind::Post, Status::Draft),
        item(&ana, ItemKind::Page, Status::Draft),
        item(&ana, ItemKind::Post, Status::Published),
    ] {
        assert!(!limited.allows(&ask(Action::ContentEdit, denied)));
    }
    assert!(!limited.allows(&ask(
        Action::ContentDelete,
        item(&ana, ItemKind::Post, Status::Draft)
    )));
    let any = grant(Action::ContentEdit)?;
    assert!(any.allows(&ask(
        Action::ContentEdit,
        item(&bo, ItemKind::Page, Status::Private)
    )));
    assert!(grant(Action::MediaUpload)?.allows(&ask(Action::MediaUpload, Resource::Site)));
    Ok(())
}

#[test]
fn rule_ids_name_the_grant_by_what_it_says() -> TestResult {
    let publish = Grant::new(
        Action::ContentPublish,
        Condition {
            own: true,
            kinds: BTreeSet::from([ItemKind::Page, ItemKind::Post]),
            statuses: BTreeSet::from([Status::Scheduled, Status::Draft]),
        },
    )?;
    let upload = grant(Action::MediaUpload)?;
    let author = Role::new(
        role_name("author")?,
        Some(DisplayName::new("Writes")?),
        names(&["contributor"])?,
        [upload.clone(), publish.clone(), upload.clone()],
    );
    assert_eq!(author.source(), DEFAULT_ROLES_FILE);
    assert_eq!(author.grants().count(), 2, "a repeated grant counts once");
    assert_eq!(
        author.rule(&publish).as_str(),
        "policy/roles.toml#author:content.publish[own,kinds=post|page,statuses=draft|scheduled]"
    );
    let moved = author.clone().defined_in("policy/team.toml");
    assert_eq!(moved.source(), "policy/team.toml");
    assert_eq!(
        moved.rule(&upload).to_string(),
        "policy/team.toml#author:media.upload"
    );
    assert_eq!(author.name().as_str(), "author");
    assert_eq!(
        author.description().map(DisplayName::as_str),
        Some("Writes")
    );
    assert_eq!(author.includes(), &names(&["contributor"])?);
    let kinds_only = Grant::new(
        Action::ContentEdit,
        Condition {
            kinds: BTreeSet::from([ItemKind::Media]),
            ..Condition::default()
        },
    )?;
    assert_eq!(
        author.rule(&kinds_only).as_str(),
        "policy/roles.toml#author:content.edit[kinds=media]"
    );
    Ok(())
}

#[test]
fn a_valid_set_answers_who_holds_what() -> TestResult {
    let set = valid_set()?;
    assert_eq!(set.roles().count(), 5);
    assert_eq!(set.admins().count(), 2);
    assert!(set.role(&role_name("editor")?).is_some());
    assert!(set.role(&role_name("ghost")?).is_none());
    assert_eq!(
        set.identity(&IdentityId::parse("admin:ana")?),
        Some(Member {
            roles: names(&["administrator"])?,
            disabled: false
        })
    );
    assert_eq!(
        set.identity(&IdentityId::parse("admin:bo")?)
            .map(|m| m.disabled),
        Some(true)
    );
    assert_eq!(set.identity(&IdentityId::parse("admin:cy")?), None);
    assert_eq!(
        set.identity(&IdentityId::parse("system:server")?)
            .map(|m| m.roles),
        Some(names(&["server"])?)
    );
    assert_eq!(
        set.identity(&IdentityId::parse("extension:acme/seo")?)
            .map(|m| m.roles),
        Some(names(&["extension"])?)
    );
    let held: Vec<Action> = set
        .grants_of(&names(&["administrator"])?)
        .into_iter()
        .map(|(_, g)| g.action())
        .collect();
    assert_eq!(
        held,
        [
            Action::PolicyChange,
            Action::TaxonomyManage,
            Action::MediaUpload
        ]
    );
    // A role reached twice counts once.
    assert_eq!(
        set.grants_of(&names(&["administrator", "writer"])?).len(),
        3
    );
    assert_eq!(set.systems().len(), 1);
    assert_eq!(set.extensions().len(), 1);
    Ok(())
}

#[test]
fn extensions_hold_the_roles_of_every_extension_and_their_own() -> TestResult {
    let acme = ExtensionId::parse("acme/seo")?;
    let roles = vec![
        role("administrator", &[], &[Action::PolicyChange])?,
        role("submit", &[], &[Action::ProposalSubmit])?,
        role("also", &[], &[Action::ProposalSubmit])?,
    ];
    let admins = vec![admin("ana", &["administrator"], false)?];
    let only_one = set(
        roles.clone(),
        admins.clone(),
        &[],
        &[(ExtensionSelector::One(acme.clone()), &["submit"])],
    )?
    .map_err(|_| InvalidValue::Empty)?;
    assert_eq!(
        only_one
            .identity(&IdentityId::Extension(acme.clone()))
            .map(|m| m.roles),
        Some(names(&["submit"])?)
    );
    assert_eq!(
        only_one.identity(&IdentityId::parse("extension:other/x")?),
        None
    );
    assert_eq!(
        only_one.identity(&IdentityId::parse("system:server")?),
        None
    );
    let both = set(
        roles,
        admins,
        &[],
        &[
            (ExtensionSelector::All, &["also"]),
            (ExtensionSelector::One(acme.clone()), &["submit"]),
        ],
    )?
    .map_err(|_| InvalidValue::Empty)?;
    assert_eq!(
        both.identity(&IdentityId::Extension(acme)).map(|m| m.roles),
        Some(names(&["also", "submit"])?)
    );
    Ok(())
}

#[test]
fn duplicates_and_unknown_roles_are_refused() -> TestResult {
    let errors = errors_of(set(
        vec![
            role("administrator", &["ghost"], &[Action::PolicyChange])?,
            role("administrator", &[], &[Action::PolicyChange])?,
            // Of two definitions, the later is kept: `ghost` is not reported.
        ],
        vec![
            admin("ana", &["administrator"], false)?,
            admin("ana", &["administrator", "phantom"], false)?,
        ],
        &[(SystemIdentity::Server, &["spectre"])],
        &[(ExtensionSelector::All, &["wraith"])],
    )?);
    let role = |n: &str| role_name(n);
    assert_eq!(
        errors,
        vec![
            InvalidValue::DuplicateRole {
                role: role("administrator")?
            },
            InvalidValue::DuplicateIdentity {
                identity: IdentityId::parse("admin:ana")?
            },
            InvalidValue::UnknownRole {
                role: role("phantom")?
            },
            InvalidValue::UnknownRole {
                role: role("spectre")?
            },
            InvalidValue::UnknownRole {
                role: role("wraith")?
            },
        ]
    );
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert_eq!(messages[0], "defines role `administrator` more than once");
    assert_eq!(messages[1], "defines identity `admin:ana` more than once");
    assert_eq!(messages[2], "names role `phantom`, which is not defined");
    Ok(())
}

#[test]
fn cycles_are_reported_once_each_naming_their_roles() -> TestResult {
    let errors = errors_of(set(
        vec![
            role("administrator", &[], &[Action::PolicyChange])?,
            role("b", &["a"], &[])?,
            role("a", &["b", "c"], &[])?,
            role("c", &["a"], &[])?,
            role("self", &["self"], &[])?,
        ],
        vec![admin("ana", &["administrator"], false)?],
        &[],
        &[],
    )?);
    assert_eq!(
        errors,
        vec![
            InvalidValue::RoleCycle {
                roles: vec![role_name("a")?, role_name("b")?]
            },
            InvalidValue::RoleCycle {
                roles: vec![role_name("a")?, role_name("c")?]
            },
            InvalidValue::RoleCycle {
                roles: vec![role_name("self")?]
            },
        ]
    );
    assert_eq!(
        errors.first().map_or_else(String::new, ToString::to_string),
        "makes roles include each other: a → b → a"
    );
    Ok(())
}

#[test]
fn roles_that_grant_a_kind_what_the_constitution_forbids_are_refused() -> TestResult {
    let errors = errors_of(set(
        vec![
            role("administrator", &[], &[Action::PolicyChange])?,
            role("editor", &["base"], &[Action::ProposalDecide])?,
            role("base", &[], &[Action::ContentEdit])?,
            role("submitter", &[], &[Action::ProposalSubmit])?,
        ],
        vec![admin("ana", &["administrator", "submitter"], false)?],
        &[(SystemIdentity::Server, &["editor"])],
        &[(ExtensionSelector::All, &["editor", "submitter"])],
    )?);
    let forbidden = |role: &str, action, kind| -> Result<InvalidValue, InvalidValue> {
        Ok(InvalidValue::ForbiddenGrant {
            role: role_name(role)?,
            action,
            kind,
        })
    };
    assert_eq!(
        errors,
        vec![
            forbidden("editor", Action::ContentEdit, IdentityKind::System)?,
            forbidden("editor", Action::ContentEdit, IdentityKind::Extension)?,
            forbidden("editor", Action::ProposalDecide, IdentityKind::System)?,
            forbidden("editor", Action::ProposalDecide, IdentityKind::Extension)?,
            forbidden("submitter", Action::ProposalSubmit, IdentityKind::Admin)?,
        ]
    );
    assert_eq!(
        errors.last().map_or_else(String::new, ToString::to_string),
        "gives role `submitter`, which grants `proposal.submit`, to admin identities; only \
         extension identities may ever be allowed `proposal.submit`"
    );
    Ok(())
}

#[test]
fn a_set_needs_an_enabled_admin_who_may_change_policy() -> TestResult {
    let roles = || -> Result<Vec<Role>, InvalidValue> {
        Ok(vec![
            role("administrator", &[], &[Action::PolicyChange])?,
            role("writer", &[], &[Action::MediaUpload])?,
        ])
    };
    for admins in [
        vec![],
        vec![admin("ana", &["writer"], false)?],
        vec![admin("ana", &["administrator"], true)?],
    ] {
        let errors = errors_of(set(roles()?, admins, &[], &[])?);
        assert_eq!(errors, vec![InvalidValue::NoAdministrator]);
    }
    // When another rule is broken, the missing administrator is not reported as well.
    let errors = errors_of(set(
        roles()?,
        vec![admin("ana", &["adminstrator"], false)?],
        &[],
        &[],
    )?);
    assert_eq!(
        errors,
        vec![InvalidValue::UnknownRole {
            role: role_name("adminstrator")?
        }]
    );
    Ok(())
}

#[test]
fn every_policy_error_names_its_rule_without_a_display_name() -> TestResult {
    let errors = [
        InvalidValue::UnknownRole {
            role: role_name("ghost")?,
        },
        InvalidValue::DuplicateRole {
            role: role_name("ghost")?,
        },
        InvalidValue::DuplicateIdentity {
            identity: IdentityId::parse("system:server")?,
        },
        InvalidValue::RoleCycle {
            roles: vec![role_name("a")?, role_name("b")?, role_name("c")?],
        },
        InvalidValue::ForbiddenGrant {
            role: role_name("a")?,
            action: Action::ProposalApply,
            kind: IdentityKind::Extension,
        },
        InvalidValue::NotAnIdentity,
        InvalidValue::UnknownAction,
        InvalidValue::UnknownSystemIdentity,
        InvalidValue::ConditionOnSiteAction,
        InvalidValue::PathActionInRole,
        InvalidValue::UnknownAdmin {
            admin: IdentityName::new("ghost")?,
        },
        InvalidValue::DuplicateKey {
            key: key(ANA_KEY)?.fingerprint().clone(),
            first: IdentityName::new("ana")?,
            second: IdentityName::new("bo")?,
        },
        InvalidValue::NoAdministrator,
    ];
    for error in errors {
        let message = error.to_string();
        assert_ne!(message, "");
        assert!(!message.contains("Secret Person"));
        assert!(std::error::Error::source(&error).is_none());
        assert_eq!(error.clone(), error);
        assert_ne!(format!("{error:?}"), "");
    }
    assert_eq!(
        InvalidValue::UnknownSystemIdentity.to_string(),
        "is not a system identity; system identities are `server`"
    );
    assert_eq!(
        InvalidValue::RoleCycle {
            roles: vec![role_name("a")?, role_name("b")?, role_name("c")?],
        }
        .to_string(),
        "makes roles include each other: a → b → c → a"
    );
    Ok(())
}

#[test]
fn decisions_allow_only_granted_questions() -> TestResult {
    let set = valid_set()?;
    let question = Question {
        identity: IdentityId::parse("admin:ana")?,
        action: Action::MediaUpload,
        resource: Resource::Site,
    };
    let fingerprint = set.fingerprint(&[]);
    let rule = RuleId::new("policy/roles.toml#writer:media.upload");
    let reasons = [
        (
            Reason::Granted { rule: rule.clone() },
            true,
            "granted",
            true,
        ),
        (Reason::NotGranted, false, "not-granted", false),
        (
            Reason::ForbiddenByPolicy { rule: rule.clone() },
            false,
            "forbidden-by-policy",
            true,
        ),
        (Reason::Forbidden, false, "forbidden", false),
        (Reason::Disabled, false, "disabled", false),
        (Reason::UnknownIdentity, false, "unknown-identity", false),
        (Reason::WrongResource, false, "wrong-resource", false),
    ];
    for (reason, allowed, name, has_rule) in reasons {
        let decision = Decision::new(question.clone(), reason.clone(), fingerprint);
        assert_eq!(decision.allowed(), allowed, "{name}");
        assert_eq!(decision.reason().as_str(), name);
        assert_eq!(decision.reason().rule().is_some(), has_rule);
        assert_eq!(decision.question(), &question);
        assert_eq!(decision.policy(), fingerprint);
    }
    assert_eq!(rule.to_string(), rule.as_str());
    assert_eq!(Resource::Site.scope(), Scope::Site);
    assert_eq!(Resource::Path("a".to_owned()).scope(), Scope::Path);
    assert_eq!(
        Resource::Item {
            kind: ItemKind::Post,
            owner: IdentityId::parse("admin:ana")?,
            status: Status::Draft
        }
        .scope(),
        Scope::Item
    );
    Ok(())
}

#[test]
fn the_fingerprint_depends_only_on_meaning() -> TestResult {
    let policy = valid_set()?;
    let fingerprint = policy.fingerprint(&["b".to_owned(), "a".to_owned()]);
    assert_eq!(
        fingerprint,
        policy.fingerprint(&["a".to_owned(), "b".to_owned()])
    );
    assert_ne!(fingerprint, policy.fingerprint(&["a".to_owned()]));
    assert_ne!(fingerprint, policy.fingerprint(&[]));
    let text = fingerprint.to_string();
    assert!(text.starts_with("sha256:"));
    assert_eq!(text.len(), 7 + 64);
    assert_eq!(fingerprint.as_bytes().len(), 32);
    // Built in another order, the set is the same.
    let reordered = set(
        valid_set()?
            .roles()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect(),
        valid_set()?
            .admins()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect(),
        &[(SystemIdentity::Server, &["server"])],
        &[(ExtensionSelector::All, &["extension"])],
    )?
    .map_err(|_| InvalidValue::Empty)?;
    assert_eq!(reordered.fingerprint(&[]), policy.fingerprint(&[]));
    // Any changed value changes it: a display name, a disabled flag, a role's description.
    let changed = |admins: Vec<AdminIdentity>, roles: Vec<Role>| -> Result<_, InvalidValue> {
        Ok(set(
            roles,
            admins,
            &[(SystemIdentity::Server, &["server"])],
            &[(
                ExtensionSelector::One(ExtensionId::parse("acme/seo")?),
                &["extension"],
            )],
        )?
        .map_err(|_| InvalidValue::Empty)?
        .fingerprint(&[]))
    };
    let roles: Vec<Role> = policy.roles().cloned().collect();
    let admins: Vec<AdminIdentity> = policy.admins().cloned().collect();
    let one_extension = changed(admins.clone(), roles.clone())?;
    assert_ne!(one_extension, policy.fingerprint(&[]));
    let renamed = vec![
        AdminIdentity::new(
            IdentityName::new("ana")?,
            DisplayName::new("Other Name")?,
            names(&["administrator"])?,
            false,
        ),
        admin("bo", &["writer"], true)?,
    ];
    assert_ne!(changed(renamed, roles.clone())?, one_extension);
    let enabled = vec![
        admin("ana", &["administrator"], false)?,
        admin("bo", &["writer"], false)?,
    ];
    assert_ne!(changed(enabled, roles.clone())?, one_extension);
    let described: Vec<Role> = roles
        .iter()
        .map(|r| {
            Ok(Role::new(
                r.name().clone(),
                Some(DisplayName::new("Described")?),
                r.includes().clone(),
                r.grants().cloned(),
            ))
        })
        .collect::<Result<_, InvalidValue>>()?;
    assert_ne!(changed(admins, described)?, one_extension);
    Ok(())
}

#[test]
fn the_fingerprint_encoding_is_stable() -> TestResult {
    // A golden value: a change here changes every site's policy fingerprint, so it must be
    // deliberate (research R9).
    assert_eq!(
        valid_set()?
            .fingerprint(&["{\"effect\":\"forbid\"}".to_owned()])
            .to_string(),
        "sha256:aaf6953eeb7fe5d6cdc95e909ca938816d8b0a494ee831bcdf444f35c00d07d9"
    );
    assert_eq!(POLICY_SCHEMA, 1);
    Ok(())
}

const ANA_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIC7pTlN1laDT6iFyPKIt8hD5lCF+l35ER6mNseZFEha0";
const BO_KEY: &str = "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBNo0IoNIZC3seTVMxKgiAN8PPNQjkek/RsEEB8xkvwCHGRvr4I28IccfKyiyC/fQSATdgj6W2X8rJV8h8jFjYYc=";

fn key(text: &str) -> Result<SigningKey, InvalidValue> {
    SigningKey::parse(text)
}

fn rule(
    index: usize,
    paths: &[&str],
    roles: &[&str],
    admins: &[&str],
) -> Result<SignerRule, InvalidValue> {
    SignerRule::new(
        "policy/signers.toml",
        index,
        paths
            .iter()
            .map(|p| PathPattern::parse(p))
            .collect::<Result<_, _>>()?,
        names(roles)?,
        admins
            .iter()
            .map(|a| IdentityName::new(*a))
            .collect::<Result<_, _>>()?,
    )
}

/// `admins` with one role, and the signer rules `rules`.
fn signers(
    admins: Vec<AdminIdentity>,
    rules: Vec<SignerRule>,
) -> Result<Result<PolicySet, Vec<InvalidValue>>, InvalidValue> {
    Ok(PolicySet::new(
        vec![role("administrator", &[], &[Action::PolicyChange])?],
        admins,
        BTreeMap::new(),
        BTreeMap::new(),
        rules,
    ))
}

#[test]
fn a_signer_is_the_admin_who_holds_the_key() -> TestResult {
    let (ana_key, bo_key) = (key(ANA_KEY)?, key(BO_KEY)?);
    let ana = admin("ana", &["administrator"], false)?.with_keys(vec![ana_key.clone()]);
    assert_eq!(ana.keys(), std::slice::from_ref(&ana_key));
    let bo = admin("bo", &["administrator"], true)?;
    assert_eq!(bo.keys(), []);
    let set = signers(vec![ana.clone(), bo], Vec::new())?.map_err(|_| InvalidValue::Empty)?;
    assert_eq!(set.signer(ana_key.fingerprint()), Some(&ana));
    assert_eq!(set.signer(bo_key.fingerprint()), None);
    assert_eq!(set.signer_rules(), []);
    Ok(())
}

#[test]
fn a_key_held_by_two_admins_is_refused() -> TestResult {
    let shared = key(ANA_KEY)?;
    let held = vec![shared.clone(), shared.clone()];
    // One admin may list a key twice: it still names one person.
    let ana = admin("ana", &["administrator"], false)?.with_keys(held);
    assert!(signers(vec![ana.clone()], Vec::new())?.is_ok());
    let bo = admin("bo", &["administrator"], false)?.with_keys(vec![shared.clone()]);
    assert_eq!(
        errors_of(signers(vec![bo, ana], Vec::new())?),
        vec![InvalidValue::DuplicateKey {
            key: shared.fingerprint().clone(),
            first: IdentityName::new("ana")?,
            second: IdentityName::new("bo")?,
        }]
    );
    Ok(())
}

#[test]
fn signer_rules_name_defined_roles_and_admins() -> TestResult {
    let ana = || admin("ana", &["administrator"], false);
    let rules = vec![
        rule(0, &["*"], &["administrator"], &[])?,
        rule(1, &["content/*"], &[], &["ana"])?,
    ];
    let set = signers(vec![ana()?], rules.clone())?.map_err(|_| InvalidValue::Empty)?;
    assert_eq!(set.signer_rules(), rules);
    let errors = errors_of(signers(
        vec![ana()?],
        vec![rule(0, &["*"], &["editor"], &["bo", "ana"])?],
    )?);
    assert_eq!(
        errors,
        vec![
            InvalidValue::UnknownRole {
                role: role_name("editor")?
            },
            InvalidValue::UnknownAdmin {
                admin: IdentityName::new("bo")?
            },
        ]
    );
    Ok(())
}

#[test]
fn roles_never_grant_repository_changes() -> TestResult {
    for own in [false, true] {
        let condition = Condition {
            own,
            ..Condition::default()
        };
        assert_eq!(
            Grant::new(Action::RepositoryChange, condition),
            Err(InvalidValue::PathActionInRole)
        );
    }
    let question = Question {
        identity: IdentityId::parse("admin:ana")?,
        action: Action::MediaUpload,
        resource: Resource::Path("site.toml".to_owned()),
    };
    assert!(!grant(Action::MediaUpload)?.allows(&question));
    Ok(())
}

#[test]
fn keys_and_signer_rules_change_the_fingerprint_but_their_order_does_not() -> TestResult {
    let (ana_key, bo_key) = (key(ANA_KEY)?, key(BO_KEY)?);
    let fingerprint = |keys: Vec<SigningKey>, rules: Vec<SignerRule>| {
        Ok::<_, InvalidValue>(
            signers(
                vec![admin("ana", &["administrator"], false)?.with_keys(keys)],
                rules,
            )?
            .map_err(|_| InvalidValue::Empty)?
            .fingerprint(&[]),
        )
    };
    let all = rule(0, &["b/*", "a/*"], &["administrator"], &[])?;
    let some = rule(1, &["c/*"], &["administrator"], &["ana"])?;
    let both = fingerprint(
        vec![ana_key.clone(), bo_key.clone()],
        vec![all.clone(), some],
    )?;
    assert_eq!(
        both,
        fingerprint(
            vec![bo_key, ana_key.clone()],
            vec![
                rule(0, &["c/*"], &["administrator"], &["ana"])?,
                rule(1, &["a/*", "b/*"], &["administrator"], &[])?,
            ],
        )?
    );
    assert_ne!(both, fingerprint(vec![ana_key.clone()], vec![all.clone()])?);
    assert_ne!(
        fingerprint(vec![ana_key], vec![all.clone()])?,
        fingerprint(Vec::new(), vec![all])?
    );
    Ok(())
}

#[test]
fn the_fingerprint_of_a_state_changes_with_each_of_its_parts() -> TestResult {
    use domain::configuration::{EnvironmentName, Fingerprint, StateFingerprint};
    use domain::repository::CommitId;

    let environment = EnvironmentName::new("production")?;
    let other_environment = EnvironmentName::new("staging")?;
    let commit = CommitId::parse(&"a".repeat(40))?;
    let other_commit = CommitId::parse(&"b".repeat(40))?;
    let (one, other) = (Fingerprint::of(b"1"), Fingerprint::of(b"2"));
    let set = valid_set()?;
    let no_policy = set.fingerprint(&[]);
    let policy = set.fingerprint(&["permit(principal, action, resource);".into()]);
    let states = [
        StateFingerprint::of(&environment, &commit, &one, &no_policy, &one, &one),
        StateFingerprint::of(&other_environment, &commit, &one, &no_policy, &one, &one),
        StateFingerprint::of(&environment, &other_commit, &one, &no_policy, &one, &one),
        StateFingerprint::of(&environment, &commit, &other, &no_policy, &one, &one),
        StateFingerprint::of(&environment, &commit, &one, &policy, &one, &one),
        StateFingerprint::of(&environment, &commit, &one, &no_policy, &one, &other),
        StateFingerprint::of(&environment, &commit, &one, &no_policy, &other, &one),
    ];
    let different: std::collections::HashSet<_> = states.iter().collect();
    assert_eq!(different.len(), states.len());
    assert_eq!(
        states[0],
        StateFingerprint::of(&environment, &commit, &one, &no_policy, &one, &one)
    );
    let shown = states[0].to_string();
    assert!(shown.starts_with("sha256:") && shown.len() == 71, "{shown}");
    Ok(())
}

/// A set in which `ana` administrates, with `publishers`.
fn with_publishers(
    publishers: Vec<Publisher>,
) -> Result<Result<PolicySet, Vec<InvalidValue>>, InvalidValue> {
    let set = signers(vec![admin("ana", &["administrator"], false)?], Vec::new())?
        .map_err(|_| InvalidValue::Empty)?;
    Ok(set.with_publishers(publishers))
}

fn publisher(name: &str, keys: &[&str]) -> Result<Publisher, InvalidValue> {
    let keys = keys.iter().map(|k| key(k)).collect::<Result<Vec<_>, _>>()?;
    Publisher::new(IdentityName::new(name)?, keys)
}

#[test]
fn a_publisher_has_one_or_more_different_keys() -> TestResult {
    assert_eq!(publisher("acme", &[]), Err(InvalidValue::TooFew { min: 1 }));
    assert_eq!(
        publisher("acme", &[ANA_KEY, ANA_KEY]),
        Err(InvalidValue::Duplicate)
    );
    let acme = publisher("acme", &[ANA_KEY])?;
    assert_eq!(acme.name().as_str(), "acme");
    assert_eq!(acme.keys(), [key(ANA_KEY)?]);
    assert!(acme.signs_with(key(ANA_KEY)?.fingerprint()));
    assert!(!acme.signs_with(key(BO_KEY)?.fingerprint()));
    Ok(())
}

#[test]
fn a_set_names_the_publishers_it_trusts() -> TestResult {
    let (zoo, acme) = (publisher("zoo", &[ANA_KEY])?, publisher("acme", &[BO_KEY])?);
    let set = with_publishers(vec![zoo.clone(), acme.clone()])?.map_err(|_| InvalidValue::Empty)?;
    assert_eq!(set.publishers().collect::<Vec<_>>(), [&acme, &zoo]);
    assert_eq!(set.publisher(&IdentityName::new("zoo")?), Some(&zoo));
    assert_eq!(set.publisher(&IdentityName::new("bar")?), None);
    Ok(())
}

#[test]
fn every_name_and_key_of_two_publishers_is_refused() -> TestResult {
    assert_eq!(
        errors_of(with_publishers(vec![
            publisher("zoo", &[ANA_KEY])?,
            publisher("acme", &[ANA_KEY])?,
            publisher("acme", &[ANA_KEY, BO_KEY])?,
        ])?),
        vec![
            InvalidValue::DuplicatePublisher {
                publisher: IdentityName::new("acme")?
            },
            InvalidValue::KeyOfTwoPublishers {
                key: key(ANA_KEY)?.fingerprint().clone(),
                first: IdentityName::new("acme")?,
            }
        ]
    );
    Ok(())
}

#[test]
fn the_policy_fingerprint_tells_publishers_and_their_keys_apart() -> TestResult {
    let of = |publishers| {
        with_publishers(publishers)?
            .map(|set| set.fingerprint(&[]))
            .map_err(|_| InvalidValue::Empty)
    };
    let none = of(Vec::new())?;
    let one = of(vec![publisher("acme", &[ANA_KEY])?])?;
    let other_key = of(vec![publisher("acme", &[BO_KEY])?])?;
    let other_name = of(vec![publisher("zoo", &[ANA_KEY])?])?;
    let both = of(vec![publisher("acme", &[ANA_KEY, BO_KEY])?])?;
    let all = BTreeSet::from([none, one, other_key, other_name, both]);
    assert_eq!(all.len(), 5);
    assert_eq!(both, of(vec![publisher("acme", &[BO_KEY, ANA_KEY])?])?);
    Ok(())
}

/// A set in which `ana` administrates, with `grants`.
fn with_grants(grants: Vec<Grants>) -> Result<Result<PolicySet, Vec<InvalidValue>>, InvalidValue> {
    let set = with_publishers(Vec::new())?.map_err(|_| InvalidValue::Empty)?;
    Ok(set.with_grants(grants))
}

fn log_for(extension: &str) -> Result<Grants, InvalidValue> {
    Grants::new(ExtensionId::parse(extension)?, vec![Capability::Log])
}

#[test]
fn grants_have_one_or_more_different_capabilities() -> TestResult {
    let gallery = ExtensionId::parse("acme/gallery")?;
    let of = |capabilities| Grants::new(gallery.clone(), capabilities);
    assert_eq!(of(Vec::new()), Err(InvalidValue::TooFew { min: 1 }));
    assert_eq!(
        of(vec![Capability::Log, Capability::Log]),
        Err(InvalidValue::Duplicate)
    );
    let grants = of(vec![Capability::Log])?;
    assert_eq!(grants.extension(), &gallery);
    assert_eq!(grants.capabilities(), &BTreeSet::from([Capability::Log]));
    Ok(())
}

#[test]
fn a_set_grants_each_extension_its_own() -> TestResult {
    let (zoo, acme) = (log_for("zoo/map")?, log_for("acme/gallery")?);
    let set = with_grants(vec![zoo.clone(), acme.clone()])?.map_err(|_| InvalidValue::Empty)?;
    assert_eq!(set.grants().collect::<Vec<_>>(), [&acme, &zoo]);
    assert_eq!(
        set.granted(zoo.extension()),
        BTreeSet::from([Capability::Log])
    );
    // Another one of the same publisher has none.
    assert_eq!(
        set.granted(&ExtensionId::parse("zoo/mop")?),
        BTreeSet::new()
    );
    Ok(())
}

#[test]
fn grants_for_one_extension_are_in_one_place() -> TestResult {
    let acme = log_for("acme/gallery")?;
    let errors = errors_of(with_grants(vec![acme.clone(), acme.clone()])?);
    let extension = acme.extension().clone();
    assert_eq!(errors, vec![InvalidValue::DuplicateGrants { extension }]);
    Ok(())
}

#[test]
fn the_policy_fingerprint_tells_grants_apart() -> TestResult {
    let of = |grants| {
        with_grants(grants)?
            .map(|set| set.fingerprint(&[]))
            .map_err(|_| InvalidValue::Empty)
    };
    let before = with_publishers(Vec::new())?
        .map(|set| set.fingerprint(&[]))
        .map_err(|_| InvalidValue::Empty)?;
    let none = of(Vec::new())?;
    let one = of(vec![log_for("acme/gallery")?])?;
    let other = of(vec![log_for("acme/map")?])?;
    let both = of(vec![log_for("acme/map")?, log_for("acme/gallery")?])?;
    assert_eq!(before, none);
    assert_eq!(BTreeSet::from([none, one, other, both]).len(), 4);
    let media = |host: &str| -> Result<Grants, InvalidValue> {
        Grants::with_media(
            ExtensionId::parse("acme/gallery")?,
            vec![Capability::ServeMedia],
            ScriptSources::default(),
            ServiceGrants::default(),
            MediaHosts::new(&[host]).map_err(|(_, error)| error)?,
        )
    };
    assert_ne!(
        of(vec![media("a.example")?])?,
        of(vec![media("b.example")?])?
    );
    Ok(())
}

#[test]
fn a_grant_for_scripts_names_their_addresses() -> TestResult {
    let id = ExtensionId::parse("acme/stats")?;
    let sources = |list: &[&str]| ScriptSources::new(list).map_err(|(_, error)| error);
    let both = vec![Capability::ProposeResponses, Capability::AddScripts];
    let given = Grants::with_scripts(id.clone(), both.clone(), sources(&["https://a.example/"])?)?;
    assert_eq!(given.scripts(), &sources(&["https://a.example/"])?);
    assert!(log_for("acme/stats")?.scripts().is_empty());
    for (capabilities, list) in [
        (both.clone(), &[][..]),
        (
            vec![Capability::ProposeResponses],
            &["https://a.example/"][..],
        ),
        (vec![Capability::AddScripts], &["https://a.example/"][..]),
    ] {
        let refused = Grants::with_scripts(id.clone(), capabilities, sources(list)?);
        assert!(
            matches!(refused, Err(InvalidValue::Malformed { .. })),
            "{list:?}"
        );
    }
    // Two servers with other addresses do not decide the same.
    let print = |list: &[&str]| {
        let grants = Grants::with_scripts(id.clone(), both.clone(), sources(list)?)?;
        let policy = with_grants(vec![grants])?.map_err(|mut errors| errors.remove(0))?;
        Ok::<_, InvalidValue>(policy.fingerprint(&[]))
    };
    assert_eq!(
        print(&["https://a.example/"])?,
        print(&["https://A.example/"])?
    );
    assert_ne!(
        print(&["https://a.example/"])?,
        print(&["https://a.example/js/"])?
    );
    Ok(())
}

/// specs/028-outbound-network contracts/configuration.md, *Policy*.
#[test]
fn a_grant_for_services_names_their_hosts() -> TestResult {
    use Capability::{CallServices, Log, WaitForServices};
    let id = ExtensionId::parse("acme/shop")?;
    let services = |list: &[(&str, bool, bool)]| {
        let one = |(host, internal, wait): &(&str, bool, bool)| {
            ServiceGrant::new(ServiceHost::parse(host)?, *internal, true, *wait)
        };
        let all = list.iter().map(one).collect::<Result<_, _>>()?;
        ServiceGrants::new(all).map_err(|(_, error)| error)
    };
    let of = |capabilities: &[Capability], services| {
        let scripts = ScriptSources::default();
        Grants::with_services(id.clone(), capabilities.to_vec(), scripts, services)
    };
    let some = services(&[("a.example", false, false)])?;
    let waits = services(&[("a.example", false, false), ("b.example", false, true)])?;
    let given = of(&[CallServices, WaitForServices], waits.clone())?;
    assert_eq!(given.services(), &waits);
    assert!(log_for("acme/shop")?.services().is_empty());
    for (capabilities, services) in [
        (&[CallServices][..], ServiceGrants::default()),
        (&[Log], some.clone()),
        (&[CallServices, WaitForServices], some.clone()),
        (&[CallServices], waits.clone()),
        (&[WaitForServices], waits.clone()),
        (&[WaitForServices], ServiceGrants::default()),
    ] {
        let refused = of(capabilities, services);
        assert!(
            matches!(refused, Err(InvalidValue::Malformed { .. })),
            "{capabilities:?}"
        );
    }
    // Two servers that grant other hosts, or grant them otherwise, do not decide the same.
    let print = |list: &[(&str, bool, bool)]| {
        let policy = with_grants(vec![of(&[CallServices], services(list)?)?])?;
        let policy = policy.map_err(|mut errors| errors.remove(0))?;
        assert_eq!(policy.grants_for(&id).map(Grants::extension), Some(&id));
        Ok::<_, InvalidValue>(policy.fingerprint(&[]))
    };
    let prints = [
        print(&[("a.example", false, false)])?,
        print(&[("a.example", true, false)])?,
        print(&[("a.example:8443", false, false)])?,
    ];
    assert_eq!(BTreeSet::from(prints).len(), 3);
    Ok(())
}

#[test]
fn a_grant_of_a_service_is_written_as_in_the_policy() -> TestResult {
    for (host, internal, encrypted, wait, text) in [
        ("a.example", false, true, false, r#""a.example""#),
        (
            "a.example",
            false,
            true,
            true,
            r#"{ host = "a.example", wait = true }"#,
        ),
        (
            "mailer:8025",
            true,
            false,
            true,
            r#"{ host = "mailer:8025", internal = true, encrypted = false, wait = true }"#,
        ),
    ] {
        let grant = ServiceGrant::new(ServiceHost::parse(host)?, internal, encrypted, wait)?;
        assert_eq!(grant.to_string(), text);
    }
    Ok(())
}
