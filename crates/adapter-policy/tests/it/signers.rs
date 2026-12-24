//! Signer rules decide who may change which paths (specs/008-commit-signer-verification
//! research.md R9; FR-005, FR-007).

use crate::support;

use std::collections::BTreeSet;

use adapter_policy::CedarEngine;
use application::policy::default_roles;
use domain::policy::{
    Action, AdminIdentity, DisplayName, IdentityId, IdentityName, PathPattern, PolicySet, Reason,
    RuleId, SignerRule,
};
use proptest::prelude::*;
use support::{admin, change, decide, default_set, load, names, set_with, site};
use testkit::conformance::policy_engine::check_paths;

const FILE: &str = "policy/signers.toml";

/// Rule `index` of `policy/signers.toml`.
fn rule(
    index: usize,
    paths: &[&str],
    roles: &[&str],
    admins: &[&str],
) -> Result<SignerRule, String> {
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let paths = paths
        .iter()
        .map(|path| PathPattern::parse(path))
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    let admins = admins
        .iter()
        .map(|name| IdentityName::new(*name))
        .collect::<Result<BTreeSet<_>, _>>()
        .map_err(text)?;
    SignerRule::new(FILE, index, paths, names(roles).map_err(text)?, admins).map_err(text)
}

/// The default roles with an editor `ed`, an author `al`, an administrator `ana`, and a disabled
/// administrator `old`, under `rules`.
fn policy(rules: Vec<SignerRule>) -> Result<PolicySet, String> {
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let admins = vec![
        admin("ed", &["editor"]).map_err(text)?,
        admin("al", &["author"]).map_err(text)?,
        admin("ana", &["administrator"]).map_err(text)?,
        AdminIdentity::new(
            IdentityName::new("old").map_err(text)?,
            DisplayName::new("Old").map_err(text)?,
            names(&["administrator"]).map_err(text)?,
            true,
        ),
    ];
    set_with(default_roles(), admins, rules)
}

/// specs/029-extension-configuration contracts/configuration.md, *Policy*: who may change the settings of
/// one extension, or those of all in one environment, may change no others.
#[test]
fn settings_are_permitted_by_extension_and_by_environment() -> Result<(), String> {
    let set = policy(vec![
        rule(0, &["settings/acme/shop/*"], &["editor"], &[])?,
        rule(1, &["settings/*/settings.staging.toml"], &["author"], &[])?,
    ])?;
    let who = |text: &str| IdentityId::parse(text).map_err(|e| e.to_string());
    let shop = Some(RuleId::new(format!("{FILE}#rules[0]")));
    let staging = Some(RuleId::new(format!("{FILE}#rules[1]")));
    let (ed, al) = (who("admin:ed")?, who("admin:al")?);
    let cases = [
        (ed.clone(), "settings/acme/shop/settings.toml", shop.clone()),
        (ed.clone(), "settings/acme/shop/settings.staging.toml", shop),
        (ed.clone(), "settings/acme/shops/settings.toml", None),
        (ed, "settings/other/shop/settings.toml", None),
        (
            al.clone(),
            "settings/acme/shop/settings.staging.toml",
            staging.clone(),
        ),
        (
            al.clone(),
            "settings/other/stats/settings.staging.toml",
            staging,
        ),
        (al.clone(), "settings/acme/shop/settings.toml", None),
        (al, "settings/acme/shop/settings.production.toml", None),
    ];
    check_paths(&CedarEngine, &set, &cases)
}

#[test]
fn a_path_is_permitted_by_the_rule_that_matches_it() -> Result<(), String> {
    let set = policy(vec![
        rule(0, &["content/*", "media/*.jpg"], &["editor"], &[])?,
        rule(1, &["site.toml"], &[], &["al"])?,
    ])?;
    let who = |text: &str| IdentityId::parse(text).map_err(|e| e.to_string());
    let content = Some(RuleId::new(format!("{FILE}#rules[0]")));
    let site = Some(RuleId::new(format!("{FILE}#rules[1]")));
    let cases = [
        (who("admin:ed")?, "content/a/b.md", content.clone()),
        (who("admin:ed")?, "media/x.jpg", content.clone()),
        (who("admin:ed")?, "media/x.png", None),
        (who("admin:ed")?, "Content/a.md", None),
        (who("admin:ed")?, "site.toml", None),
        (who("admin:al")?, "site.toml", site),
        (who("admin:al")?, "content/a.md", None),
        // An administrator's role includes the editor's.
        (who("admin:ana")?, "content/a.md", content),
        (who("admin:ana")?, "policy/roles.toml", None),
        (who("admin:nobody")?, "content/a.md", None),
        (who("system:server")?, "content/a.md", None),
        (who("extension:acme/seo")?, "content/a.md", None),
    ];
    check_paths(&CedarEngine, &set, &cases)?;
    // A disabled admin is denied before the engine is asked.
    let policy = load(set, &[]).map_err(|e| e.to_string())?;
    let old = change("admin:old", "content/a.md").map_err(|e| e.to_string())?;
    assert!(!decide(&policy, old).allowed());
    Ok(())
}

#[test]
fn a_forbid_in_a_cedar_file_wins() -> Result<(), String> {
    let forbid = r#"@id("frozen")
forbid(principal, action == Whisper::Action::"repository.change", resource)
when { context.path like "content/old/*" };"#;
    let policy = load(default_set()?, &[("frozen.cedar", forbid)]).map_err(|e| e.to_string())?;
    let ask = |path: &str| change("admin:ana", path).map_err(|e| e.to_string());
    let denied = decide(&policy, ask("content/old/a.md")?);
    assert!(!denied.allowed());
    assert_eq!(
        denied.reason().rule().map(|rule| rule.as_str().to_owned()),
        Some("frozen".to_owned())
    );
    assert!(decide(&policy, ask("content/a.md")?).allowed());
    Ok(())
}

#[test]
fn a_question_about_the_wrong_kind_of_resource_is_denied() -> Result<(), String> {
    let policy = load(default_set()?, &[]).map_err(|e| e.to_string())?;
    let question = site("admin:ana", Action::RepositoryChange).map_err(|e| e.to_string())?;
    let decision = decide(&policy, question);
    assert!(!decision.allowed());
    assert!(!matches!(decision.reason(), Reason::Granted { .. }));
    Ok(())
}

/// Whether `pattern`, in which `*` matches any characters, matches all of `text`.
fn matches(pattern: &[char], text: &[char]) -> bool {
    match (pattern.split_first(), text.split_first()) {
        (None, None) => true,
        (Some(('*', rest)), _) => {
            matches(rest, text) || text.split_first().is_some_and(|(_, t)| matches(pattern, t))
        }
        (Some((p, rest)), Some((t, text))) => p == t && matches(rest, text),
        _ => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn cedar_matches_paths_as_the_reference_does(
        pattern in "[ab*\"?\\[é]{1,6}(/[ab*.]{1,3})?",
        path in "[ab\"?\\[é]{1,6}(/[ab.]{1,3})?",
    ) {
        // Patterns the rules refuse, such as those with `\`, are not this test's concern.
        let Ok(rule) = rule(0, &[&pattern], &[], &["al"]) else {
            return Ok(());
        };
        let set = policy(vec![rule]).map_err(TestCaseError::fail)?;
        let policy = load(set, &[]).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let question = change("admin:al", &path).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), path.chars().collect());
        prop_assert_eq!(decide(&policy, question).allowed(), matches(&p, &t));
    }
}
