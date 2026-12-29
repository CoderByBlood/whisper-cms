//! Contract tests of `validate_policy_files` with hand-built files (data-model.md "Policy files";
//! FR-014 to FR-017).

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::{
    Invalid, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};
use application::policy::validate_policy_files;
use domain::policy::{Action, ExtensionSelector, SystemIdentity};
use support::{abs, entry, table, text};

fn directory() -> PathBuf {
    PathBuf::from(abs("/site/repository/policy"))
}

fn roles_path() -> PathBuf {
    directory().join("roles.toml")
}

fn identities_path() -> PathBuf {
    directory().join("identities.toml")
}

fn node(line: u32, value: Value) -> Node {
    Node {
        position: Position::new(line, 1),
        value,
    }
}

fn array(line: u32, items: &[&str]) -> Value {
    Value::Array(items.iter().map(|item| node(line, text(item))).collect())
}

/// A file at `path` with `schema = 1`, `kind`, and `entries` from line 3.
fn policy_file(path: &Path, kind: &str, entries: Vec<(Key, Node)>) -> SourceFile {
    let mut all = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "kind", text(kind)),
    ];
    all.extend(entries);
    SourceFile {
        path: path.to_path_buf(),
        root: node(1, Value::Table(all)),
    }
}

/// A grant of `action` on `line`, with `extra` entries.
fn grant(line: u32, action: &str, extra: Vec<(Key, Node)>) -> Node {
    let mut entries = vec![entry(line, "action", text(action))];
    entries.extend(extra);
    node(line, table(entries))
}

/// The role `name` on `line`, including `includes`, with `grants`.
fn role(line: u32, name: &str, includes: &[&str], grants: Vec<Node>) -> (Key, Node) {
    entry(
        line,
        name,
        table(vec![
            entry(line + 1, "description", text("A role")),
            entry(line + 2, "includes", array(line + 2, includes)),
            entry(line + 3, "grants", Value::Array(grants)),
        ]),
    )
}

/// The `administrator` role, granting `policy.change`, on line 4.
fn administrator() -> (Key, Node) {
    role(
        4,
        "administrator",
        &[],
        vec![grant(7, "policy.change", vec![])],
    )
}

fn roles_file(roles: Vec<(Key, Node)>) -> SourceFile {
    policy_file(
        &roles_path(),
        "roles",
        vec![entry(3, "roles", table(roles))],
    )
}

/// The admin `name` on `line`, holding `roles`.
fn admin(line: u32, name: &str, roles: &[&str]) -> (Key, Node) {
    entry(
        line,
        name,
        table(vec![
            entry(line + 1, "name", text("A person")),
            entry(line + 2, "roles", array(line + 2, roles)),
        ]),
    )
}

/// A system or extension entry on `line`, holding `roles`.
fn member(line: u32, name: &str, roles: &[&str]) -> (Key, Node) {
    entry(
        line,
        name,
        table(vec![entry(line + 1, "roles", array(line + 1, roles))]),
    )
}

fn identities_file(groups: Vec<(Key, Node)>) -> SourceFile {
    policy_file(&identities_path(), "identities", groups)
}

/// `admins` holding `admin:ana` as administrator.
fn admins() -> (Key, Node) {
    entry(
        3,
        "admins",
        table(vec![admin(4, "ana", &["administrator"])]),
    )
}

fn validate(files: &[SourceFile]) -> Result<domain::policy::PolicySet, Invalid> {
    validate_policy_files(&directory(), files)
}

fn problems(invalid: &Invalid) -> Vec<&Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .collect()
}

/// The code, setting, and line of each problem, or nothing when the files are valid.
fn found(files: &[SourceFile]) -> Vec<(ProblemCode, String, Option<u32>)> {
    validate(files).err().map_or_else(Vec::new, |invalid| {
        problems(&invalid)
            .into_iter()
            .map(|p| {
                (
                    p.code,
                    p.setting.clone().unwrap_or_default(),
                    p.position.map(|position| position.line),
                )
            })
            .collect()
    })
}

/// The problem of `files`, when they have exactly one.
fn only(files: &[SourceFile]) -> Option<Problem> {
    let invalid = validate(files).err()?;
    match problems(&invalid).as_slice() {
        [problem] => Some((*problem).clone()),
        _ => None,
    }
}

#[test]
fn valid_files_give_the_policy_set() {
    let roles = roles_file(vec![
        administrator(),
        role(
            10,
            "writer",
            &[],
            vec![grant(
                13,
                "content.edit",
                vec![
                    entry(13, "own", Value::Boolean(true)),
                    entry(13, "kinds", array(13, &["post", "page"])),
                    entry(13, "statuses", array(13, &["draft"])),
                ],
            )],
        ),
    ]);
    let identities = identities_file(vec![
        entry(
            3,
            "admins",
            table(vec![
                admin(4, "ana", &["administrator"]),
                (
                    Key {
                        name: "bo".to_owned(),
                        position: Position::new(7, 1),
                    },
                    node(
                        7,
                        table(vec![
                            entry(8, "name", text("Bo")),
                            entry(9, "roles", array(9, &["writer"])),
                            entry(10, "disabled", Value::Boolean(true)),
                        ]),
                    ),
                ),
            ]),
        ),
        entry(11, "systems", table(vec![member(12, "server", &[])])),
        entry(
            14,
            "extensions",
            table(vec![member(15, "*", &[]), member(17, "acme/seo", &[])]),
        ),
    ]);
    let set = validate(&[roles, identities]).unwrap();
    let names: Vec<&str> = set.roles().map(|r| r.name().as_str()).collect();
    assert_eq!(names, ["administrator", "writer"]);
    assert!(set.roles().all(|r| r.source() == "policy/roles.toml"));
    let writer = set.roles().find(|r| r.name().as_str() == "writer").unwrap();
    let grant = writer.grants().next().unwrap();
    assert_eq!(grant.action(), Action::ContentEdit);
    assert!(grant.condition().own);
    assert_eq!(grant.condition().kinds.len(), 2);
    let bo = set.admins().find(|a| a.name().as_str() == "bo").unwrap();
    assert!(bo.disabled());
    assert_eq!(bo.display().as_str(), "Bo");
    assert!(set.systems().contains_key(&SystemIdentity::Server));
    assert_eq!(set.extensions().len(), 2);
    assert!(set.extensions().contains_key(&ExtensionSelector::All));
}

#[test]
fn every_file_needs_a_table_a_schema_and_a_kind() {
    let not_a_table = SourceFile {
        path: roles_path(),
        root: node(1, Value::Integer(3)),
    };
    let problem = only(&[not_a_table]).unwrap();
    assert_eq!(problem.code, ProblemCode::WrongType);
    assert_eq!(problem.expected.as_deref(), Some("a table"));

    let bare = SourceFile {
        path: roles_path(),
        root: node(1, table(vec![])),
    };
    assert_eq!(
        found(&[bare]),
        [
            (ProblemCode::MissingSetting, "schema".to_owned(), Some(1)),
            (ProblemCode::MissingSetting, "kind".to_owned(), Some(1)),
        ]
    );
    let typed = SourceFile {
        path: roles_path(),
        root: node(
            1,
            table(vec![
                entry(1, "schema", text("1")),
                entry(2, "kind", Value::Integer(1)),
            ]),
        ),
    };
    assert_eq!(
        found(&[typed]),
        [
            (ProblemCode::WrongType, "schema".to_owned(), Some(1)),
            (ProblemCode::WrongType, "kind".to_owned(), Some(2)),
        ]
    );
    let newer = SourceFile {
        path: roles_path(),
        root: node(
            1,
            table(vec![
                entry(1, "schema", Value::Integer(2)),
                entry(2, "kind", text("rules")),
            ]),
        ),
    };
    let found = found(&[newer]);
    assert_eq!(
        found,
        [
            (ProblemCode::UnsupportedSchema, "schema".to_owned(), Some(1)),
            (ProblemCode::UnsupportedKind, "kind".to_owned(), Some(2)),
        ]
    );
}

#[test]
fn unknown_keys_are_reported_with_suggestions() {
    let mut roles = roles_file(vec![administrator()]);
    if let Value::Table(entries) = &mut roles.root.value {
        entries.push(entry(20, "rolse", table(vec![])));
    }
    let mut identities = identities_file(vec![admins()]);
    if let Value::Table(entries) = &mut identities.root.value {
        entries.push(entry(20, "admin", table(vec![])));
    }
    let invalid = validate(&[roles, identities]).unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 2, "{all:#?}");
    assert!(all.iter().all(|p| p.code == ProblemCode::UnknownSetting));
    let helps: Vec<_> = all
        .iter()
        .map(|p| p.help.clone().unwrap_or_default())
        .collect();
    assert!(
        helps.contains(&"did you mean `roles`?".to_owned()),
        "{helps:?}"
    );
    assert!(
        helps.contains(&"did you mean `admins`?".to_owned()),
        "{helps:?}"
    );
}

#[test]
fn the_roles_table_must_exist_and_hold_roles() {
    let missing = policy_file(&roles_path(), "roles", vec![]);
    assert_eq!(
        found(&[missing]),
        [(ProblemCode::MissingSetting, "roles".to_owned(), Some(1))]
    );
    let wrong = policy_file(&roles_path(), "roles", vec![entry(3, "roles", text("x"))]);
    assert_eq!(
        found(&[wrong]),
        [(ProblemCode::WrongType, "roles".to_owned(), Some(3))]
    );
    assert_eq!(
        found(&[roles_file(vec![])]),
        [(ProblemCode::InvalidValue, "roles".to_owned(), Some(3))]
    );
}

#[test]
fn role_names_must_be_valid_and_defined_once() {
    let bad = roles_file(vec![administrator(), role(10, "Bad Name", &[], vec![])]);
    assert_eq!(
        found(&[bad]),
        [(
            ProblemCode::InvalidValue,
            "roles.Bad Name".to_owned(),
            Some(10)
        )]
    );
    let first = roles_file(vec![administrator()]);
    let mut second = roles_file(vec![role(20, "administrator", &[], vec![])]);
    second.path = directory().join("more.toml");
    let problem = only(&[first, second, identities_file(vec![admins()])]).unwrap();
    assert_eq!(problem.code, ProblemCode::DuplicateRole);
    assert_eq!(problem.file, directory().join("more.toml"));
    assert_eq!(problem.position.map(|p| p.line), Some(20));
}

#[test]
fn role_entries_are_checked() {
    let not_table = roles_file(vec![administrator(), entry(10, "writer", text("x"))]);
    assert_eq!(
        found(&[not_table]),
        [(ProblemCode::WrongType, "roles.writer".to_owned(), Some(10))]
    );
    let entries = vec![
        entry(11, "description", Value::Integer(1)),
        entry(12, "includes", text("x")),
        entry(13, "grants", text("x")),
        entry(14, "grant", table(vec![])),
    ];
    let odd = roles_file(vec![administrator(), entry(10, "writer", table(entries))]);
    let found = found(&[odd]);
    assert_eq!(
        found,
        [
            (
                ProblemCode::WrongType,
                "roles.writer.description".to_owned(),
                Some(11)
            ),
            (
                ProblemCode::WrongType,
                "roles.writer.includes".to_owned(),
                Some(12)
            ),
            (
                ProblemCode::WrongType,
                "roles.writer.grants".to_owned(),
                Some(13)
            ),
            (
                ProblemCode::UnknownSetting,
                "roles.writer.grant".to_owned(),
                Some(14)
            ),
        ]
    );
    let empty_description = roles_file(vec![
        administrator(),
        entry(
            10,
            "writer",
            table(vec![
                entry(11, "description", text("")),
                entry(
                    12,
                    "includes",
                    Value::Array(vec![node(12, Value::Integer(1))]),
                ),
            ]),
        ),
    ]);
    let found = self::found(&[empty_description]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].1, "roles.writer.description");
    assert_eq!(
        found[1],
        (
            ProblemCode::WrongType,
            "roles.writer.includes".to_owned(),
            Some(12)
        )
    );
    let bad_include = roles_file(vec![
        administrator(),
        role(10, "writer", &["Not A Role"], vec![]),
    ]);
    assert_eq!(
        self::found(&[bad_include]),
        [(
            ProblemCode::InvalidValue,
            "roles.writer.includes".to_owned(),
            Some(12)
        )]
    );
}

#[test]
fn grants_are_checked() {
    let grants = vec![
        node(14, text("content.edit")),
        node(15, table(vec![entry(15, "own", Value::Boolean(true))])),
        grant(16, "content.edti", vec![]),
        node(17, table(vec![entry(17, "action", Value::Integer(1))])),
        grant(18, "content.edit", vec![entry(18, "own", text("yes"))]),
        grant(
            19,
            "content.edit",
            vec![entry(19, "kinds", array(19, &["posts"]))],
        ),
        grant(
            20,
            "content.edit",
            vec![entry(20, "statuses", array(20, &["drafts"]))],
        ),
        grant(
            21,
            "media.upload",
            vec![entry(21, "own", Value::Boolean(true))],
        ),
        grant(22, "content.edit", vec![entry(22, "who", text("me"))]),
        grant(23, "content.edit", vec![entry(23, "kinds", text("post"))]),
    ];
    let roles = roles_file(vec![administrator(), role(10, "writer", &[], grants)]);
    let invalid = validate(&[roles]).unwrap_err();
    let all = problems(&invalid);
    let summary: Vec<(ProblemCode, &str, Option<u32>)> = all
        .iter()
        .map(|p| {
            (
                p.code,
                p.setting.as_deref().unwrap_or_default(),
                p.position.map(|p| p.line),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (ProblemCode::WrongType, "roles.writer.grants[0]", Some(14)),
            (
                ProblemCode::MissingSetting,
                "roles.writer.grants[1].action",
                Some(15)
            ),
            (
                ProblemCode::UnknownAction,
                "roles.writer.grants[2].action",
                Some(16)
            ),
            (
                ProblemCode::WrongType,
                "roles.writer.grants[3].action",
                Some(17)
            ),
            (
                ProblemCode::WrongType,
                "roles.writer.grants[4].own",
                Some(18)
            ),
            (
                ProblemCode::InvalidValue,
                "roles.writer.grants[5].kinds",
                Some(19)
            ),
            (
                ProblemCode::InvalidValue,
                "roles.writer.grants[6].statuses",
                Some(20)
            ),
            (
                ProblemCode::ConditionOnSiteAction,
                "roles.writer.grants[7]",
                Some(21)
            ),
            (
                ProblemCode::UnknownSetting,
                "roles.writer.grants[8].who",
                Some(22)
            ),
            (
                ProblemCode::WrongType,
                "roles.writer.grants[9].kinds",
                Some(23)
            ),
        ]
    );
    let help = |n: usize| all[n].help.clone().unwrap_or_default();
    assert_eq!(help(2), "did you mean `content.edit`?");
    assert_eq!(help(5), "did you mean `post`?");
    assert_eq!(help(6), "did you mean `draft`?");
    assert_eq!(
        all[2].expected.as_deref(),
        Some("an action from the catalogue in docs/guide/policy.md")
    );
    assert_eq!(
        all[5].expected.as_deref(),
        Some("one of `post`, `page`, `media`")
    );
}

#[test]
fn identities_are_checked() {
    let groups = vec![
        entry(3, "admins", text("x")),
        entry(
            4,
            "systems",
            table(vec![
                member(5, "printer", &["server"]),
                entry(7, "server", text("x")),
            ]),
        ),
        entry(
            8,
            "extensions",
            table(vec![
                member(9, "not-an-id", &[]),
                member(11, "acme/seo", &[]),
            ]),
        ),
    ];
    let identities = identities_file(groups);
    let found = found(&[roles_file(vec![administrator()]), identities]);
    assert_eq!(
        found,
        [
            (ProblemCode::WrongType, "admins".to_owned(), Some(3)),
            (
                ProblemCode::InvalidValue,
                "systems.printer".to_owned(),
                Some(5)
            ),
            (ProblemCode::WrongType, "systems.server".to_owned(), Some(7)),
            (
                ProblemCode::InvalidValue,
                "extensions.not-an-id".to_owned(),
                Some(9)
            ),
        ]
    );
}

#[test]
fn admin_entries_are_checked() {
    let entries = vec![
        entry(4, "Bad Name", table(vec![])),
        (
            Key {
                name: "ana".to_owned(),
                position: Position::new(6, 1),
            },
            node(
                6,
                table(vec![
                    entry(7, "name", Value::Integer(1)),
                    entry(8, "roles", array(8, &["administrator"])),
                    entry(9, "disabled", text("no")),
                    entry(10, "nmae", text("x")),
                ]),
            ),
        ),
    ];
    let identities = identities_file(vec![entry(3, "admins", table(entries))]);
    let found = found(&[roles_file(vec![administrator()]), identities]);
    assert_eq!(
        found,
        [
            (
                ProblemCode::InvalidValue,
                "admins.Bad Name".to_owned(),
                Some(4)
            ),
            (
                ProblemCode::MissingSetting,
                "admins.Bad Name.roles".to_owned(),
                Some(4)
            ),
            (
                ProblemCode::MissingSetting,
                "admins.Bad Name.name".to_owned(),
                Some(4)
            ),
            (
                ProblemCode::WrongType,
                "admins.ana.name".to_owned(),
                Some(7)
            ),
            (
                ProblemCode::WrongType,
                "admins.ana.disabled".to_owned(),
                Some(9)
            ),
            (
                ProblemCode::UnknownSetting,
                "admins.ana.nmae".to_owned(),
                Some(10)
            ),
        ]
    );
}

#[test]
fn an_identity_is_defined_once() {
    let first = identities_file(vec![admins()]);
    let mut second = identities_file(vec![admins()]);
    second.path = directory().join("more.toml");
    let problem = only(&[roles_file(vec![administrator()]), first, second]).unwrap();
    assert_eq!(problem.code, ProblemCode::DuplicateIdentity);
    assert_eq!(problem.message, "`admins.ana` is defined more than once");
    assert_eq!(problem.file, directory().join("more.toml"));
}

#[test]
fn unknown_roles_are_reported_where_they_are_named() {
    let roles = roles_file(vec![
        administrator(),
        role(10, "writer", &["editr"], vec![]),
    ]);
    let identities = identities_file(vec![entry(
        3,
        "admins",
        table(vec![admin(4, "ana", &["administrator", "editr"])]),
    )]);
    let invalid = validate(&[roles, identities]).unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 2, "{all:#?}");
    for problem in &all {
        assert_eq!(problem.code, ProblemCode::UnknownRole);
        assert!(
            problem.message.contains("names role `editr`"),
            "{}",
            problem.message
        );
    }
    let settings: Vec<_> = all
        .iter()
        .map(|p| p.setting.clone().unwrap_or_default())
        .collect();
    assert!(settings.contains(&"roles.writer.includes".to_owned()));
    assert!(settings.contains(&"admins.ana.roles".to_owned()));
    let suggested = roles_file(vec![
        administrator(),
        role(10, "writer", &["administrater"], vec![]),
    ]);
    let problem = only(&[suggested, identities_file(vec![admins()])]).unwrap();
    assert_eq!(
        problem.help.as_deref(),
        Some("did you mean `administrator`?")
    );
}

#[test]
fn forbidden_grants_are_reported_where_the_role_is_given() {
    let roles = roles_file(vec![administrator()]);
    let identities = identities_file(vec![
        admins(),
        entry(
            8,
            "extensions",
            table(vec![member(9, "acme/seo", &["administrator"])]),
        ),
    ]);
    let problems_found = found(&[roles, identities]);
    assert_ne!(problems_found, Vec::new());
    for problem in &problems_found {
        assert_eq!(
            problem,
            &(
                ProblemCode::ForbiddenGrant,
                "extensions.acme/seo.roles".to_owned(),
                Some(10)
            )
        );
    }
}

#[test]
fn a_cycle_is_reported_at_the_first_roles_includes() {
    let roles = roles_file(vec![
        administrator(),
        role(10, "b", &["a"], vec![]),
        role(20, "a", &["b"], vec![]),
    ]);
    let problem = only(&[roles, identities_file(vec![admins()])]).unwrap();
    assert_eq!(problem.code, ProblemCode::RoleCycle);
    assert_eq!(problem.setting.as_deref(), Some("roles.a.includes"));
    assert_eq!(problem.position.map(|p| p.line), Some(22));
    assert!(problem.message.contains("a → b → a"), "{}", problem.message);
}

#[test]
fn a_set_without_an_administrator_is_refused() {
    let without = identities_file(vec![entry(3, "admins", table(vec![admin(4, "ana", &[])]))]);
    let problem = only(&[roles_file(vec![administrator()]), without]).unwrap();
    assert_eq!(problem.code, ProblemCode::NoAdministrator);
    assert_eq!(problem.file, identities_path());
    assert_eq!(problem.setting.as_deref(), Some("admins"));
    assert!(
        problem
            .help
            .as_deref()
            .unwrap_or_default()
            .contains("policy.change")
    );
    let no_identities = only(&[roles_file(vec![administrator()])]).unwrap();
    assert_eq!(no_identities.code, ProblemCode::NoAdministrator);
    assert_eq!(no_identities.file, directory());
}

#[test]
fn independent_problems_in_the_set_are_reported_with_those_in_the_files() {
    // A misspelled action, a cycle, and an extension given an admin role: three independent
    // problems, all reported in one run (FR-016).
    let roles = roles_file(vec![
        administrator(),
        role(10, "b", &["a"], vec![grant(14, "content.publsh", vec![])]),
        role(20, "a", &["b"], vec![]),
    ]);
    let identities = identities_file(vec![
        admins(),
        entry(
            8,
            "extensions",
            table(vec![member(9, "acme/seo", &["administrator"])]),
        ),
    ]);
    let codes: Vec<ProblemCode> = found(&[roles, identities])
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    assert_eq!(
        codes,
        [
            ProblemCode::UnknownAction,
            ProblemCode::RoleCycle,
            ProblemCode::ForbiddenGrant
        ]
    );
}

#[test]
fn set_problems_that_unread_parts_could_cause_wait_for_valid_files() {
    // `writer` cannot be read, so the role given to `bo` looks undefined; and the only
    // administrator's grant is misspelled, so no one seems able to change policy. Neither is
    // reported until the files are valid on their own.
    let roles = roles_file(vec![
        role(
            4,
            "administrator",
            &[],
            vec![grant(7, "policy.chnage", vec![])],
        ),
        entry(10, "writer", Value::Integer(3)),
    ]);
    let identities = identities_file(vec![entry(
        3,
        "admins",
        table(vec![
            admin(4, "ana", &["administrator"]),
            admin(8, "bo", &["writer"]),
        ]),
    )]);
    let codes: Vec<ProblemCode> = found(&[roles, identities])
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    assert_eq!(codes, [ProblemCode::UnknownAction, ProblemCode::WrongType]);
}

/// A role for a system that may not have it is told where it is given.
#[test]
fn a_forbidden_grant_of_a_system_is_reported_there_too() {
    let identities = identities_file(vec![
        admins(),
        entry(
            8,
            "systems",
            table(vec![member(9, "server", &["administrator"])]),
        ),
    ]);
    let found = found(&[roles_file(vec![administrator()]), identities]);
    assert_ne!(found, []);
    for (code, setting, line) in &found {
        assert_eq!(*code, ProblemCode::ForbiddenGrant);
        assert_eq!(
            (setting.as_str(), *line),
            ("systems.server.roles", Some(10))
        );
    }
}
