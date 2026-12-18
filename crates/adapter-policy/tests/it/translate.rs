//! TOML roles become Cedar policies that decide as written (research R6; US4 scenarios 1–3).

use crate::support;

use adapter_policy::{CedarEngine, cedar_schema};
use application::policy::{PolicyEngine, default_roles};
use domain::policy::{
    Action, Condition, DisplayName, Grant, ItemKind, Reason, Role, RoleName, Status,
};
use support::{admin, decide, default_set, item, load, names, set, site};

type TestResult = Result<(), String>;

#[expect(
    clippy::needless_pass_by_value,
    reason = "used as a `map_err` function"
)]
fn text<E: ToString>(e: E) -> String {
    e.to_string()
}

fn role(name: &str, includes: &[&str], grants: Vec<Grant>) -> Result<Role, String> {
    Ok(Role::new(
        RoleName::new(name).map_err(text)?,
        Some(DisplayName::new("A role").map_err(text)?),
        names(includes).map_err(text)?,
        grants,
    ))
}

fn grant(
    action: Action,
    own: bool,
    kinds: &[ItemKind],
    statuses: &[Status],
) -> Result<Grant, String> {
    Grant::new(
        action,
        Condition {
            own,
            kinds: kinds.iter().copied().collect(),
            statuses: statuses.iter().copied().collect(),
        },
    )
    .map_err(text)
}

/// The administrator role, so a set is valid.
fn administrator() -> Result<Role, String> {
    role(
        "administrator",
        &[],
        vec![grant(Action::PolicyChange, false, &[], &[])?],
    )
}

#[test]
fn the_generated_schema_is_valid_cedar_with_every_action() -> TestResult {
    let schema = cedar_schema();
    let _ = cedar_policy::Schema::from_cedarschema_str(&schema).map_err(text)?;
    for action in Action::ALL {
        assert!(schema.contains(&format!("action \"{action}\"")), "{action}");
    }
    assert!(schema.contains(r#"action "proposal.submit" appliesTo { principal: [Extension]"#));
    assert!(schema.contains(r#"action "content.edit" appliesTo { principal: [Admin], resource: [Site], context: { item: Item } }"#));
    Ok(())
}

#[test]
fn the_default_roles_compile_with_no_cedar_files() -> TestResult {
    let compiled = CedarEngine.compile(&default_set()?, &[]).map_err(text)?;
    assert_eq!(CedarEngine.canonical(&compiled), Vec::<String>::new());
    assert_eq!(default_roles().len(), 6);
    Ok(())
}

#[test]
fn included_roles_give_their_grants_and_name_their_rules() -> TestResult {
    let roles = vec![
        administrator()?,
        role("a", &["b"], vec![])?,
        role("b", &["c"], vec![])?,
        role(
            "c",
            &[],
            vec![grant(Action::TaxonomyManage, false, &[], &[])?],
        )?,
    ];
    let policy = load(
        set(
            roles,
            vec![
                admin("ana", &["administrator"]).map_err(text)?,
                admin("bo", &["a"]).map_err(text)?,
            ],
        )?,
        &[],
    )
    .map_err(text)?;
    let decision = decide(
        &policy,
        site("admin:bo", Action::TaxonomyManage).map_err(text)?,
    );
    assert_eq!(
        decision.reason(),
        &Reason::Granted {
            rule: domain::policy::RuleId::new("policy/roles.toml#c:taxonomy.manage")
        }
    );
    let denied = decide(
        &policy,
        site("admin:bo", Action::MediaUpload).map_err(text)?,
    );
    assert_eq!(denied.reason(), &Reason::NotGranted);
    Ok(())
}

#[test]
fn kinds_statuses_and_ownership_limit_item_grants() -> TestResult {
    let roles = vec![
        administrator()?,
        role(
            "pages",
            &[],
            vec![grant(Action::ContentEdit, false, &[ItemKind::Page], &[])?],
        )?,
        role(
            "drafts",
            &[],
            vec![grant(Action::ContentEdit, false, &[], &[Status::Draft])?],
        )?,
        role(
            "mine",
            &[],
            vec![grant(Action::ContentEdit, true, &[], &[])?],
        )?,
    ];
    let admins = vec![
        admin("ana", &["administrator"]).map_err(text)?,
        admin("pa", &["pages"]).map_err(text)?,
        admin("dr", &["drafts"]).map_err(text)?,
        admin("mi", &["mine"]).map_err(text)?,
    ];
    let policy = load(set(roles, admins)?, &[]).map_err(text)?;
    let cases = [
        (
            "admin:pa",
            ItemKind::Page,
            "admin:ana",
            Status::Published,
            true,
        ),
        (
            "admin:pa",
            ItemKind::Post,
            "admin:ana",
            Status::Draft,
            false,
        ),
        ("admin:dr", ItemKind::Post, "admin:ana", Status::Draft, true),
        (
            "admin:dr",
            ItemKind::Post,
            "admin:ana",
            Status::Scheduled,
            false,
        ),
        (
            "admin:mi",
            ItemKind::Page,
            "admin:mi",
            Status::Private,
            true,
        ),
        (
            "admin:mi",
            ItemKind::Page,
            "admin:ana",
            Status::Private,
            false,
        ),
    ];
    for (who, kind, owner, status, allowed) in cases {
        let question = item(who, Action::ContentEdit, kind, owner, status).map_err(text)?;
        assert_eq!(
            decide(&policy, question).allowed(),
            allowed,
            "{who} {kind} {owner} {status}"
        );
    }
    Ok(())
}

#[test]
fn the_first_allowing_rule_in_byte_order_decides() -> TestResult {
    let roles = vec![
        administrator()?,
        role(
            "writer",
            &[],
            vec![
                grant(Action::ContentEdit, false, &[], &[])?,
                grant(Action::ContentEdit, true, &[ItemKind::Post], &[])?,
            ],
        )?,
    ];
    let policy = load(
        set(
            roles,
            vec![admin("ana", &["administrator", "writer"]).map_err(text)?],
        )?,
        &[],
    )
    .map_err(text)?;
    let question = item(
        "admin:ana",
        Action::ContentEdit,
        ItemKind::Post,
        "admin:ana",
        Status::Draft,
    )
    .map_err(text)?;
    let decision = decide(&policy, question);
    assert_eq!(
        decision.reason().rule().map(|r| r.as_str().to_owned()),
        Some("policy/roles.toml#writer:content.edit".to_owned())
    );
    Ok(())
}

#[test]
fn file_names_that_need_escaping_still_compile() -> TestResult {
    let odd = role(
        "odd",
        &[],
        vec![grant(Action::MediaUpload, false, &[], &[])?],
    )?
    .defined_in("policy/we\"ird\\name.toml");
    let policy = load(
        set(
            vec![administrator()?, odd],
            vec![admin("ana", &["administrator", "odd"]).map_err(text)?],
        )?,
        &[],
    )
    .map_err(text)?;
    let decision = decide(
        &policy,
        site("admin:ana", Action::MediaUpload).map_err(text)?,
    );
    assert_eq!(
        decision.reason().rule().map(|r| r.as_str().to_owned()),
        Some("policy/we\"ird\\name.toml#odd:media.upload".to_owned())
    );
    Ok(())
}
