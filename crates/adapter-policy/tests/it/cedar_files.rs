//! The owner's Cedar files: checked with positions, evaluated with the TOML roles, `forbid`
//! overriding `permit` (FR-009, FR-014a; research R7).

use crate::support;

use adapter_policy::CedarEngine;
use application::configuration::{Invalid, Position, ProblemCode};
use application::policy::PolicyEngine;
use domain::policy::{Action, ItemKind, Reason, RuleId, Status};
use support::{cedar, decide, default_set, item, load};

type TestResult = Result<(), String>;

/// A problem's code, file name, position, and message.
type Found = (ProblemCode, String, Option<Position>, String);

/// The problems of compiling the default set with `files`: code, file name, position, message.
fn problems(files: &[(&str, &str)]) -> Result<Vec<Found>, String> {
    let error: Invalid = CedarEngine
        .compile(&default_set()?, &cedar(files))
        .err()
        .ok_or("the files compiled")?;
    Ok(error
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .map(|p| {
            let name = p
                .file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            (p.code, name, p.position, p.message.clone())
        })
        .collect())
}

const NO_PAGE_DELETES: &str = r#"// Pages are never deleted, whatever a role grants.
@id("no-page-deletes")
forbid(principal, action == Whisper::Action::"content.delete", resource)
when { context.item.kind == "page" };
"#;

#[test]
fn a_forbid_overrides_a_toml_grant_and_is_named() -> TestResult {
    let policy =
        load(default_set()?, &[("rules.cedar", NO_PAGE_DELETES)]).map_err(|e| e.to_string())?;
    let page = item(
        "admin:editor",
        Action::ContentDelete,
        ItemKind::Page,
        "admin:ana",
        Status::Draft,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(
        decide(&policy, page).reason(),
        &Reason::ForbiddenByPolicy {
            rule: RuleId::new("no-page-deletes")
        }
    );
    let post = item(
        "admin:editor",
        Action::ContentDelete,
        ItemKind::Post,
        "admin:ana",
        Status::Draft,
    )
    .map_err(|e| e.to_string())?;
    assert!(decide(&policy, post).allowed());
    assert_eq!(CedarEngine.canonical(&policy.compiled).len(), 1);
    Ok(())
}

#[test]
fn policies_without_an_id_are_numbered_in_their_file() -> TestResult {
    let text = "permit(principal, action == Whisper::Action::\"media.upload\", resource);\n\
                permit(principal, action == Whisper::Action::\"taxonomy.manage\", resource);\n";
    let policy = load(default_set()?, &[("extra.cedar", text)]).map_err(|e| e.to_string())?;
    let rule = |action| {
        support::site("admin:contributor", action)
            .map(|q| {
                decide(&policy, q)
                    .reason()
                    .rule()
                    .map(|r| r.as_str().to_owned())
            })
            .map_err(|e| e.to_string())
    };
    assert_eq!(
        rule(Action::MediaUpload)?,
        Some("policy/extra.cedar#1".to_owned())
    );
    assert_eq!(
        rule(Action::TaxonomyManage)?,
        Some("policy/extra.cedar#2".to_owned())
    );
    Ok(())
}

#[test]
fn syntax_errors_are_reported_with_their_position() -> TestResult {
    let found = problems(&[(
        "bad.cedar",
        "permit(principal, action, resource)\nwhen { 1 + };\n",
    )])?;
    assert_ne!(found, Vec::new());
    for (code, file, position, _) in &found {
        assert_eq!(*code, ProblemCode::CedarSyntax);
        assert_eq!(file, "bad.cedar");
        assert_eq!(position.map(|p| p.line), Some(2));
    }
    Ok(())
}

#[test]
fn policies_that_do_not_fit_the_schema_are_invalid() -> TestResult {
    let text = "@id(\"typo\")\npermit(principal, action == Whisper::Action::\"content.edti\", resource);\n\
                @id(\"attr\")\npermit(principal, action == Whisper::Action::\"media.upload\", resource)\n  when { context.item.kind == \"post\" };\n";
    let found = problems(&[("rules.cedar", text)])?;
    assert!(found.len() >= 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|(code, file, _, _)| *code == ProblemCode::CedarInvalid && file == "rules.cedar")
    );
    assert!(
        found
            .iter()
            .any(|(_, _, position, message)| message.contains("`typo`")
                && position.is_some_and(|p| p.line == 2))
    );
    assert!(
        found
            .iter()
            .any(|(_, _, position, message)| message.contains("`attr`")
                && position.is_some_and(|p| p.line == 5))
    );
    Ok(())
}

#[test]
fn extension_functions_are_not_available() -> TestResult {
    let text = "permit(principal, action == Whisper::Action::\"media.upload\", resource)\n  when { ip(\"127.0.0.1\").isLoopback() };\n";
    let found = problems(&[("ip.cedar", text)])?;
    assert_ne!(found, Vec::new());
    Ok(())
}

#[test]
fn permits_that_break_the_constitution_are_invalid() -> TestResult {
    let text = "@id(\"ext-edit\")\npermit(principal is Whisper::Extension, action == Whisper::Action::\"content.edit\", resource);\n\
                @id(\"server-all\")\npermit(principal == Whisper::System::\"server\", action, resource);\n\
                @id(\"ext-many\")\npermit(principal is Whisper::Extension in Whisper::Role::\"extension\", action in [Whisper::Action::\"proposal.submit\", Whisper::Action::\"policy.change\"], resource);\n";
    let found = problems(&[("bad.cedar", text)])?;
    let messages: Vec<&str> = found.iter().map(|(_, _, _, m)| m.as_str()).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`ext-edit` permits extension identities `content.edit`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`server-all` permits system identities `policy.change`")),
        "{messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("`server-all` permits system identities `proposal.apply`"))
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`ext-many` permits extension identities `policy.change`"))
    );
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("`ext-many` permits extension identities `proposal.submit`"))
    );
    // A forbid, an admin permit, and a permit for any principal break no rule.
    // Record keys named like extension functions are data, not calls.
    let fine = "forbid(principal is Whisper::Extension, action, resource);\n\
                permit(principal, action == Whisper::Action::\"media.upload\", resource) when { {ip: \"a\", decimal: {datetime: 1}}.ip == \"a\" };\n\
                permit(principal is Whisper::Admin, action == Whisper::Action::\"policy.change\", resource);\n\
                permit(principal in Whisper::Role::\"editor\", action == Whisper::Action::\"media.upload\", resource);\n";
    load(default_set()?, &[("fine.cedar", fine)]).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn identifiers_must_differ_across_files() -> TestResult {
    let one = "@id(\"same\")\npermit(principal, action == Whisper::Action::\"media.upload\", resource);\n";
    let found = problems(&[("a.cedar", one), ("b.cedar", one)])?;
    assert!(found.iter().any(
        |(code, file, _, message)| *code == ProblemCode::CedarInvalid
            && file == "b.cedar"
            && message.contains("`same`")
    ));
    Ok(())
}
