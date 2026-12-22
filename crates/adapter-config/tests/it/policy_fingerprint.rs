//! The policy fingerprint depends only on the rules: the order of roles, grants, and admins,
//! comments, and spacing in the TOML files never change it, and any changed rule does (FR-018,
//! SC-004).

use std::fs;
use std::path::Path;

use adapter_config::{TomlFiles, render_identities, render_roles};
use application::policy::{Identities, default_roles, load_policy};
use domain::policy::{AdminIdentity, DisplayName, IdentityName, PolicyFingerprint, Role, RoleName};
use proptest::prelude::*;
use testkit::fakes::{FakeMetrics, FakePolicyEngine};

/// The starter identities of `admin:ana` and two more admins.
fn identities() -> Result<Identities, String> {
    let text = |e: domain::configuration::InvalidValue| e.to_string();
    let mut identities = Identities::starter(
        IdentityName::new("ana").map_err(text)?,
        DisplayName::new("Ana").map_err(text)?,
        Vec::new(),
    );
    for (name, role) in [("bo", "author"), ("cy", "editor")] {
        identities.admins.push(AdminIdentity::new(
            IdentityName::new(name).map_err(text)?,
            DisplayName::new(name.to_uppercase()).map_err(text)?,
            [RoleName::new(role).map_err(text)?].into(),
            false,
        ));
    }
    Ok(identities)
}

/// `role` with its grants in reverse order.
fn reversed(role: &Role) -> Role {
    let mut grants: Vec<_> = role.grants().cloned().collect();
    grants.reverse();
    Role::new(
        role.name().clone(),
        role.description().cloned(),
        role.includes().clone(),
        grants,
    )
}

/// The fingerprint of a site whose policy files hold `roles` and `identities`.
fn fingerprint(roles: &str, identities: &str) -> Result<PolicyFingerprint, String> {
    fingerprint_of(&[("roles.toml", roles), ("identities.toml", identities)])
}

/// The fingerprint of a site whose policy has `files`.
fn fingerprint_of(files: &[(&str, &str)]) -> Result<PolicyFingerprint, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let policy = dir.path().join("policy");
    fs::create_dir(&policy).map_err(|e| e.to_string())?;
    for (name, text) in files {
        fs::write(policy.join(name), text).map_err(|e| e.to_string())?;
    }
    load_policy(
        &TomlFiles,
        &FakePolicyEngine::default(),
        &FakeMetrics::default(),
        Path::new(dir.path()),
    )
    .map(|loaded| loaded.fingerprint)
    .map_err(|e| e.to_string())
}

/// `text` without comments or blank lines, and with `=` unspaced.
fn restyled(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .fold(String::new(), |mut all, line| {
            all.push_str(&line.replace(" = ", "="));
            all.push('\n');
            all
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn order_comments_and_spacing_do_not_change_the_fingerprint(
        roles in Just(default_roles()).prop_shuffle(),
        flips in prop::collection::vec(any::<bool>(), 6),
        admins in Just(identities().map_or_else(|_| Vec::new(), |i| i.admins)).prop_shuffle(),
        restyle in any::<bool>(),
    ) {
        let base = identities().map_err(TestCaseError::fail)?;
        let expected = fingerprint(&render_roles(&default_roles()), &render_identities(&base))
            .map_err(TestCaseError::fail)?;
        let roles: Vec<Role> = roles
            .iter()
            .zip(flips.iter().chain(std::iter::repeat(&false)))
            .map(|(role, flip)| if *flip { reversed(role) } else { role.clone() })
            .collect();
        let people = Identities { admins, ..base };
        let (roles, people) = (render_roles(&roles), render_identities(&people));
        let (roles, people) = if restyle {
            (restyled(&roles), restyled(&people))
        } else {
            (roles, people)
        };
        let actual = fingerprint(&roles, &people).map_err(TestCaseError::fail)?;
        prop_assert_eq!(expected, actual);
    }
}

#[test]
fn a_changed_rule_changes_the_fingerprint() {
    let people = render_identities(&identities().unwrap());
    let roles = render_roles(&default_roles());
    let base = fingerprint(&roles, &people).unwrap();
    let changes = [
        (
            roles.replacen("\"draft\"", "\"scheduled\"", 1),
            people.clone(),
        ),
        (roles.replacen("own = true, ", "", 1), people.clone()),
        (
            roles.replacen("includes = [\"contributor\"]", "includes = []", 1),
            people.clone(),
        ),
        (
            roles.clone(),
            people.replacen("roles = [\"author\"]", "roles = [\"editor\"]", 1),
        ),
        (
            roles.clone(),
            format!("{people}\n[admins.dee]\nname = \"Dee\"\nroles = []\n"),
        ),
    ];
    for (changed_roles, changed_people) in changes {
        assert_ne!(
            changed_roles.clone() + &changed_people,
            roles.clone() + &people
        );
        assert_ne!(fingerprint(&changed_roles, &changed_people).unwrap(), base);
    }
}

/// specs/026-plugin-response-proposals FR-017.
#[test]
fn where_scripts_may_come_from_is_a_rule() {
    let people = render_identities(&identities().unwrap());
    let roles = render_roles(&default_roles());
    let with = |scripts: &str| {
        let grants = format!(
            "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/stats\"]\n\
             capabilities = [\"add-scripts\", \"propose-responses\"]\nscripts = [{scripts}]\n"
        );
        let files = [
            ("roles.toml", roles.as_str()),
            ("identities.toml", people.as_str()),
            ("grants.toml", grants.as_str()),
        ];
        fingerprint_of(&files).unwrap()
    };
    let (a, b) = ("\"https://a.example/js/\"", "\"https://b.example/s.js\"");
    let both = with(&format!("{a}, {b}"));
    assert_eq!(with(&format!("{b}, {a}")), both);
    assert_ne!(with(a), both);
    assert_ne!(with(a), with(b));
}
