//! Contract tests of signing keys and signers files in `validate_policy_files`, and of
//! `load_policy_at` (specs/008-commit-signer-verification/data-model.md; FR-004 to FR-008).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::{
    Invalid, Key, Node, Position, Problem, ProblemCode, SourceFile, Value,
};
use application::policy::{
    Identities, PolicyEngine, default_roles, default_signers, load_policy_at, validate_policy_files,
};
use application::repository::{GitError, SiteRepositories};
use domain::configuration::{BranchName, RepositorySource};
use domain::policy::{PolicySet, SigningKey};
use domain::repository::{CommitId, EntryKind};
use support::{entry, policy_set, table, text};
use testkit::fakes::{
    FakeConfigurationFiles, FakeCredentials, FakePolicyEngine, FakeRepositories, FakeRepository,
    identities_document, roles_document, signers_document,
};
use testkit::git::Signer;

const DIRECTORY: &str = "policy";

fn node(line: u32, value: Value) -> Node {
    Node {
        position: Position::new(line, 1),
        value,
    }
}

/// An array of `items`, on lines `line`, `line + 1`, and so on.
fn array(line: u32, items: &[&str]) -> Value {
    Value::Array(
        (line..)
            .zip(items)
            .map(|(line, item)| node(line, text(item)))
            .collect(),
    )
}

fn file(name: &str, root: Node) -> SourceFile {
    SourceFile {
        path: Path::new(DIRECTORY).join(name),
        root,
    }
}

/// A file `name` of kind `kind` holding `entries` from line 3.
fn policy_file(name: &str, kind: &str, entries: Vec<(Key, Node)>) -> SourceFile {
    let mut all = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "kind", text(kind)),
    ];
    all.extend(entries);
    file(name, node(1, Value::Table(all)))
}

fn roles() -> SourceFile {
    file("roles.toml", roles_document(&default_roles()))
}

/// An administrator `ana` on line 4 and an author `bo` on line 14, with `extra` entries each.
fn identities(ana: Vec<(Key, Node)>, bo: Vec<(Key, Node)>) -> SourceFile {
    let person = |line: u32, role: &str, extra: Vec<(Key, Node)>| {
        let mut entries = vec![
            entry(line + 1, "name", text("A person")),
            entry(line + 2, "roles", array(line + 2, &[role])),
        ];
        entries.extend(extra);
        table(entries)
    };
    let admins = table(vec![
        entry(4, "ana", person(4, "administrator", ana)),
        entry(14, "bo", person(14, "author", bo)),
    ]);
    policy_file(
        "identities.toml",
        "identities",
        vec![entry(3, "admins", admins)],
    )
}

/// A signers file `name` of `rules`.
fn signers(name: &str, rules: Vec<Node>) -> SourceFile {
    policy_file(
        name,
        "signers",
        vec![entry(3, "rules", Value::Array(rules))],
    )
}

/// A rule on `line`: `paths`, `roles`, and `admins` on the three lines after it.
fn rule(line: u32, paths: &[&str], roles: &[&str], admins: &[&str]) -> Node {
    node(
        line,
        table(vec![
            entry(line + 1, "paths", array(line + 1, paths)),
            entry(line + 2, "roles", array(line + 2, roles)),
            entry(line + 3, "admins", array(line + 3, admins)),
        ]),
    )
}

fn validate(files: &[SourceFile]) -> Result<PolicySet, Invalid> {
    validate_policy_files(Path::new(DIRECTORY), files)
}

fn problems(invalid: &Invalid) -> Vec<&Problem> {
    invalid
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter())
        .collect()
}

/// The file name, setting, line, and code of each problem of `files`.
fn found(files: &[SourceFile]) -> Vec<(String, String, u32, ProblemCode)> {
    validate(files).err().map_or_else(Vec::new, |invalid| {
        problems(&invalid)
            .into_iter()
            .map(|p| {
                (
                    p.file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    p.setting.clone().unwrap_or_default(),
                    p.position.map_or(0, |position| position.line),
                    p.code,
                )
            })
            .collect()
    })
}

fn key(seed: u8) -> SigningKey {
    Signer::new(seed).unwrap().key().clone()
}

/// `keys = [...]` on `line`.
fn keys(line: u32, keys: &[&str]) -> Vec<(Key, Node)> {
    vec![entry(line, "keys", array(line, keys))]
}

#[test]
fn keys_and_rules_from_several_files_make_one_set() {
    let (one, two) = (key(1), key(2));
    let set = validate(&[
        roles(),
        identities(
            keys(7, &[&format!("{one} ana@laptop"), &two.to_string()]),
            Vec::new(),
        ),
        signers("a.toml", vec![rule(4, &["*"], &["administrator"], &[])]),
        signers(
            "b.toml",
            vec![
                rule(4, &["content/*"], &["author"], &[]),
                rule(8, &["media/*", "site.toml"], &[], &["bo"]),
            ],
        ),
    ])
    .unwrap();
    for key in [&one, &two] {
        assert_eq!(
            set.signer(key.fingerprint()).map(|a| a.name().to_string()),
            Some("ana".to_owned())
        );
    }
    assert_eq!(set.signer(key(3).fingerprint()), None);
    let rules: Vec<String> = set
        .signer_rules()
        .iter()
        .map(|rule| rule.rule().to_string())
        .collect();
    assert_eq!(
        rules,
        [
            "policy/a.toml#rules[0]",
            "policy/b.toml#rules[0]",
            "policy/b.toml#rules[1]"
        ]
    );
}

#[test]
fn key_problems_are_reported_where_they_are() {
    let bad = |text: &str| {
        found(&[
            roles(),
            identities(keys(7, &[&key(1).to_string(), text]), Vec::new()),
        ])
    };
    for text in [
        "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAAAAQ==",
        "ssh-ed25519 ???",
        "ssh-ed25519",
        "",
    ] {
        let [(file, setting, line, code)] = bad(text).try_into().unwrap();
        assert_eq!(
            (file.as_str(), setting.as_str(), line, code),
            (
                "identities.toml",
                "admins.ana.keys",
                8,
                ProblemCode::InvalidValue
            ),
            "{text}"
        );
    }
    // The same key twice for one admin is harmless; for two admins it is a problem.
    let one = key(1).to_string();
    let twice = found(&[roles(), identities(keys(7, &[&one, &one]), Vec::new())]);
    assert_eq!(twice, []);
    let invalid =
        validate(&[roles(), identities(keys(7, &[&one]), keys(17, &[&one]))]).unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 1, "{all:#?}");
    assert_eq!(all[0].position.map(|p| p.line), Some(17));
    assert_eq!(all[0].setting.as_deref(), Some("admins.bo.keys"));
    assert!(all[0].message.contains("ana"), "{}", all[0].message);
    assert!(!all[0].message.contains("AAAA"), "{}", all[0].message);
}

#[test]
fn keys_must_be_texts_and_belong_to_admins() {
    let typed = found(&[
        roles(),
        identities(vec![entry(7, "keys", Value::Integer(1))], Vec::new()),
    ]);
    assert_eq!(
        typed,
        [(
            "identities.toml".to_owned(),
            "admins.ana.keys".to_owned(),
            7,
            ProblemCode::WrongType
        )]
    );
    let server = policy_file(
        "systems.toml",
        "identities",
        vec![entry(
            3,
            "systems",
            table(vec![entry(
                4,
                "server",
                table(vec![
                    entry(5, "roles", array(5, &["server"])),
                    entry(6, "keys", array(6, &[&key(1).to_string()])),
                ]),
            )]),
        )],
    );
    let all = found(&[roles(), identities(Vec::new(), Vec::new()), server]);
    assert_eq!(
        all,
        [(
            "systems.toml".to_owned(),
            "systems.server.keys".to_owned(),
            6,
            ProblemCode::UnknownSetting
        )]
    );
}

#[test]
fn rule_problems_are_reported_where_they_are() {
    let of = |rules: Vec<Node>| {
        found(&[
            roles(),
            identities(Vec::new(), Vec::new()),
            signers("signers.toml", rules),
        ])
        .into_iter()
        .map(|(file, setting, line, code)| {
            assert_eq!(file, "signers.toml");
            (setting, line, code)
        })
        .collect::<Vec<_>>()
    };
    let invalid = ProblemCode::InvalidValue;
    let at = |setting: &str, line: u32, code| vec![(setting.to_owned(), line, code)];
    assert_eq!(of(Vec::new()), at("rules", 3, invalid));
    assert_eq!(
        of(vec![node(4, Value::Integer(1))]),
        at("rules[0]", 4, ProblemCode::WrongType)
    );
    assert_eq!(
        of(vec![rule(4, &[], &["author"], &[])]),
        at("rules[0].paths", 5, invalid)
    );
    for pattern in ["", "/site.toml", "content\\*"] {
        assert_eq!(
            of(vec![rule(4, &["*", pattern], &["author"], &[])]),
            at("rules[0].paths", 6, invalid),
            "{pattern}"
        );
    }
    assert_eq!(
        of(vec![
            rule(4, &["*"], &["author"], &[]),
            rule(8, &["*"], &[], &[])
        ]),
        at("rules[1]", 8, invalid)
    );
    assert_eq!(
        of(vec![rule(4, &["*"], &["Not A Role"], &[])]),
        at("rules[0].roles", 6, invalid)
    );
    assert_eq!(
        of(vec![rule(4, &["*"], &[], &["Not A Name"])]),
        at("rules[0].admins", 7, invalid)
    );
    assert_eq!(
        of(vec![node(
            4,
            table(vec![entry(5, "roles", array(5, &["author"]))])
        )]),
        at("rules[0].paths", 4, ProblemCode::MissingSetting)
    );
    assert_eq!(
        of(vec![node(
            4,
            table(vec![
                entry(5, "paths", Value::Integer(1)),
                entry(6, "role", array(6, &["author"]))
            ])
        )]),
        [
            ("rules[0].paths".to_owned(), 5, ProblemCode::WrongType),
            ("rules[0].role".to_owned(), 6, ProblemCode::UnknownSetting),
        ]
    );
}

#[test]
fn a_signers_file_must_hold_rules() {
    let of = |entries| {
        found(&[
            roles(),
            identities(Vec::new(), Vec::new()),
            policy_file("signers.toml", "signers", entries),
        ])
    };
    let one = |line, code| [("signers.toml".to_owned(), "rules".to_owned(), line, code)];
    assert_eq!(of(Vec::new()), one(1, ProblemCode::MissingSetting));
    assert_eq!(
        of(vec![entry(3, "rules", Value::Integer(1))]),
        one(3, ProblemCode::WrongType)
    );
}

#[test]
fn unknown_roles_and_admins_wait_until_every_file_is_valid() {
    let rules = || {
        signers(
            "signers.toml",
            vec![rule(4, &["*"], &["auther"], &["anna"])],
        )
    };
    let invalid = validate(&[roles(), identities(Vec::new(), Vec::new()), rules()]).unwrap_err();
    let all: Vec<_> = problems(&invalid)
        .into_iter()
        .map(|p| {
            (
                p.setting.clone().unwrap_or_default(),
                p.position.map_or(0, |p| p.line),
                p.help.clone().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(all.len(), 2, "{all:#?}");
    assert!(all.contains(&(
        "rules[0].roles".to_owned(),
        6,
        "did you mean `author`?".to_owned()
    )));
    assert!(all.contains(&(
        "rules[0].admins".to_owned(),
        7,
        "did you mean `ana`?".to_owned()
    )));
    let others = found(&[
        roles(),
        identities(keys(7, &["nonsense"]), Vec::new()),
        rules(),
    ]);
    assert_eq!(others.len(), 1, "{others:#?}");
}

#[test]
fn a_role_cannot_grant_paths() {
    let granting = policy_file(
        "more.toml",
        "roles",
        vec![entry(
            3,
            "roles",
            table(vec![entry(
                4,
                "committer",
                table(vec![entry(
                    5,
                    "grants",
                    Value::Array(vec![node(
                        6,
                        table(vec![entry(6, "action", text("repository.change"))]),
                    )]),
                )]),
            )]),
        )],
    );
    let invalid = validate(&[roles(), identities(Vec::new(), Vec::new()), granting]).unwrap_err();
    let all = problems(&invalid);
    assert_eq!(all.len(), 1, "{all:#?}");
    assert_eq!(all[0].position.map(|p| p.line), Some(6));
    assert_eq!(
        all[0].help.as_deref(),
        Some("grant paths in a signers file, `kind = \"signers\"`")
    );
}

/// A clone of a site whose only commit holds `files`, and the commit.
fn committed(files: &[(&str, EntryKind, &str)]) -> (FakeRepositories, FakeRepository, CommitId) {
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let files: Vec<_> = files
        .iter()
        .map(|(path, kind, text)| (*path, *kind, text.as_bytes()))
        .collect();
    let commit = repositories
        .remote(&source)
        .commit_kinds(&BranchName::new("main").unwrap(), &files);
    let clone = repositories
        .clone_from(
            &source,
            Path::new("/c"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    (repositories, clone, commit)
}

/// The documents `set` is written as, which the fake files parse.
fn documents(set: &PolicySet) -> FakeConfigurationFiles {
    let roles: Vec<_> = set.roles().cloned().collect();
    FakeConfigurationFiles::default()
        .with_document("roles", roles_document(&roles))
        .with_document("identities", identities_document(&Identities::of(set)))
        .with_document("signers", signers_document(set.signer_rules()))
}

const FILES: [(&str, EntryKind, &str); 4] = [
    ("policy/identities.toml", EntryKind::File, "identities"),
    ("policy/roles.toml", EntryKind::File, "roles"),
    ("policy/signers.toml", EntryKind::File, "signers"),
    ("policy/extra.cedar", EntryKind::File, "forbid"),
];

#[test]
fn the_policy_of_a_commit_loads_as_files_do() {
    let set = policy_set().unwrap();
    let (_, clone, commit) = committed(&FILES);
    let engine = FakePolicyEngine::default();
    let loaded = load_policy_at(&clone, &documents(&set), &engine, &commit)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.set, set);
    assert_eq!(loaded.compiled, ["forbid"]);
    assert_eq!(
        loaded.fingerprint,
        set.fingerprint(&engine.canonical(&loaded.compiled))
    );
    let files: Vec<PathBuf> = [
        "extra.cedar",
        "identities.toml",
        "roles.toml",
        "signers.toml",
    ]
    .iter()
    .map(|name| Path::new(DIRECTORY).join(name))
    .collect();
    assert_eq!(loaded.files, files);
    assert_eq!(default_signers().len(), 1);
}

#[test]
fn a_commit_s_policy_problems_are_those_of_its_files() {
    let set = policy_set().unwrap();
    let load = |files: &[(&str, EntryKind, &str)]| {
        let (_, clone, commit) = committed(files);
        let invalid = load_policy_at(
            &clone,
            &documents(&set),
            &FakePolicyEngine::default(),
            &commit,
        )
        .unwrap()
        .unwrap_err();
        problems(&invalid)
            .into_iter()
            .map(|p| (p.file.clone(), p.code))
            .collect::<Vec<_>>()
    };
    let at = |name: &str, code| vec![(Path::new(DIRECTORY).join(name), code)];
    let missing = vec![(PathBuf::from(DIRECTORY), ProblemCode::NotFound)];
    assert_eq!(load(&[("site.toml", EntryKind::File, "")]), missing);
    let not_a_directory = load(&[("policy", EntryKind::File, "")]);
    assert_eq!(not_a_directory.len(), 1);
    let with = |path, kind, text| {
        let mut files = FILES.to_vec();
        files.push((path, kind, text));
        load(&files)
    };
    assert_eq!(
        with("policy/notes.md", EntryKind::File, ""),
        at("notes.md", ProblemCode::UnexpectedFile)
    );
    assert_eq!(
        with("policy/link.toml", EntryKind::Link, "roles"),
        at("link.toml", ProblemCode::IsLink)
    );
    assert_eq!(
        with("policy/more.toml/a", EntryKind::File, "roles"),
        at("more.toml", ProblemCode::Unreadable)
    );
    assert_eq!(
        with("policy/bad.toml", EntryKind::File, "nonsense"),
        at("bad.toml", ProblemCode::Syntax)
    );
    assert_eq!(
        with("policy/bad\u{1b}.toml", EntryKind::File, "roles"),
        at("bad\u{1b}.toml", ProblemCode::Unreadable)
    );
    let large = "x".repeat(16 * 1024 * 1024 + 1);
    assert_eq!(
        with("policy/large.cedar", EntryKind::File, &large),
        at("large.cedar", ProblemCode::TooLarge)
    );
    assert_eq!(
        with("policy/marked.cedar", EntryKind::File, "\u{feff}permit"),
        at("marked.cedar", ProblemCode::ByteOrderMark)
    );
}

#[test]
fn a_repository_that_cannot_be_read_is_not_an_invalid_policy() {
    let set = policy_set().unwrap();
    let (repositories, clone, commit) = committed(&FILES);
    for operation in ["list", "read"] {
        let error = GitError::Damaged {
            reason: operation.to_owned(),
        };
        repositories.fail(operation, error.clone());
        assert_eq!(
            load_policy_at(
                &clone,
                &documents(&set),
                &FakePolicyEngine::default(),
                &commit
            )
            .unwrap_err(),
            error
        );
    }
}
