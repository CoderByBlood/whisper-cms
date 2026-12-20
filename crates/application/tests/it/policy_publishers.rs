//! Contract tests of publishers files in `validate_policy_files`
//! (specs/020-extension-packages/contracts/manifest.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::{Invalid, Key, Node, Position, ProblemCode, SourceFile, Value};
use application::policy::{default_roles, validate_policy_files};
use domain::policy::{IdentityName, PolicySet, SigningKey};
use support::{entry, table, text};
use testkit::fakes::roles_document;
use testkit::git::Signer;

pub const DIRECTORY: &str = "policy";

pub fn node(line: u32, value: Value) -> Node {
    Node {
        position: Position::new(line, 1),
        value,
    }
}

/// `keys = [...]` on `line`, each key on a line of its own from there.
fn keys(line: u32, keys: &[&str]) -> (Key, Node) {
    let items = (line..)
        .zip(keys)
        .map(|(line, key)| node(line, text(key)))
        .collect();
    entry(line, "keys", Value::Array(items))
}

/// A file `name` of kind `kind` holding `entries`.
pub fn file(name: &str, kind: &str, entries: Vec<(Key, Node)>) -> SourceFile {
    let mut all = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "kind", text(kind)),
    ];
    all.extend(entries);
    SourceFile {
        path: Path::new(DIRECTORY).join(name),
        root: node(1, Value::Table(all)),
    }
}

/// A publishers file `name` of the table `publishers` on line 3.
fn publishers(name: &str, publishers: Vec<(Key, Node)>) -> SourceFile {
    file(
        name,
        "publishers",
        vec![entry(3, "publishers", table(publishers))],
    )
}

/// The files of the policy of one administrator, and `files`.
pub fn with_administrator(files: Vec<SourceFile>) -> Vec<SourceFile> {
    let ana = table(vec![
        entry(5, "name", text("A person")),
        entry(
            6,
            "roles",
            Value::Array(vec![node(6, text("administrator"))]),
        ),
    ]);
    let mut all = vec![
        SourceFile {
            path: PathBuf::from("policy/roles.toml"),
            root: roles_document(&default_roles()),
        },
        file(
            "identities.toml",
            "identities",
            vec![entry(3, "admins", table(vec![entry(4, "ana", ana)]))],
        ),
    ];
    all.extend(files);
    all
}

/// The policy of one administrator with `files` added.
pub fn validate(files: Vec<SourceFile>) -> Result<PolicySet, Invalid> {
    validate_policy_files(Path::new(DIRECTORY), &with_administrator(files))
}

/// The setting, line, and code of each problem of `files`.
fn found(files: Vec<SourceFile>) -> Vec<(String, u32, ProblemCode)> {
    validate(files).err().map_or_else(Vec::new, |invalid| {
        invalid
            .files
            .iter()
            .flat_map(|(_, problems)| problems.iter())
            .map(|p| {
                (
                    p.setting.clone().unwrap_or_default(),
                    p.position.map_or(0, |position| position.line),
                    p.code,
                )
            })
            .collect()
    })
}

fn problem(setting: &str, line: u32, code: ProblemCode) -> (String, u32, ProblemCode) {
    (setting.to_owned(), line, code)
}

fn key(seed: u8) -> SigningKey {
    Signer::new(seed).unwrap().key().clone()
}

#[test]
fn publishers_from_several_files_make_one_policy() {
    let (one, two, three) = (key(1), key(2), key(3));
    let set = validate(vec![
        publishers(
            "publishers.toml",
            vec![entry(
                4,
                "acme",
                table(vec![keys(
                    5,
                    &[&format!("{one} releases@acme"), &two.to_string()],
                )]),
            )],
        ),
        publishers(
            "more.toml",
            vec![entry(4, "zoo", table(vec![keys(5, &[&three.to_string()])]))],
        ),
    ])
    .unwrap();
    let names: Vec<&str> = set.publishers().map(|p| p.name().as_str()).collect();
    assert_eq!(names, ["acme", "zoo"]);
    let acme = set.publisher(&IdentityName::new("acme").unwrap()).unwrap();
    assert!(acme.signs_with(one.fingerprint()));
    assert!(acme.signs_with(two.fingerprint()));
    assert!(!acme.signs_with(three.fingerprint()));
}

#[test]
fn a_policy_without_publishers_trusts_none() {
    let set = validate(Vec::new()).unwrap();
    assert_eq!(set.publishers().count(), 0);
}

#[test]
fn a_file_without_publishers_is_a_problem() {
    assert_eq!(
        found(vec![file("p.toml", "publishers", Vec::new())]),
        [problem("publishers", 1, ProblemCode::MissingSetting)]
    );
    assert_eq!(
        found(vec![publishers("p.toml", Vec::new())]),
        [problem("publishers", 3, ProblemCode::InvalidValue)]
    );
    assert_eq!(
        found(vec![file(
            "p.toml",
            "publishers",
            vec![entry(3, "publishers", text("acme"))]
        )]),
        [problem("publishers", 3, ProblemCode::WrongType)]
    );
}

#[test]
fn every_problem_of_a_publisher_is_reported_where_it_is() {
    let one = key(1).to_string();
    let files = vec![publishers(
        "p.toml",
        vec![
            entry(4, "Acme", table(vec![keys(5, &[&one])])),
            entry(6, "bar", text("key")),
            entry(7, "cup", table(Vec::new())),
            entry(8, "dot", table(vec![keys(9, &[])])),
            entry(10, "eve", table(vec![keys(11, &["ssh-dss AAAA"])])),
            entry(
                12,
                "fox",
                table(vec![keys(13, &[&one]), entry(14, "key", text("x"))]),
            ),
            entry(15, "gnu", table(vec![entry(16, "keys", text(&one))])),
        ],
    )];
    assert_eq!(
        found(files),
        [
            problem("publishers.Acme", 4, ProblemCode::InvalidValue),
            problem("publishers.bar", 6, ProblemCode::WrongType),
            problem("publishers.cup.keys", 7, ProblemCode::MissingSetting),
            problem("publishers.dot.keys", 9, ProblemCode::InvalidValue),
            problem("publishers.eve.keys", 11, ProblemCode::InvalidValue),
            problem("publishers.fox.key", 14, ProblemCode::UnknownSetting),
            problem("publishers.gnu.keys", 16, ProblemCode::WrongType),
        ]
    );
}

#[test]
fn a_publisher_is_defined_once_and_shares_no_key() {
    let (one, two) = (key(1).to_string(), key(2).to_string());
    let acme = |line: u32, key: &str| entry(line, "acme", table(vec![keys(line + 1, &[key])]));
    assert_eq!(
        found(vec![
            publishers("a.toml", vec![acme(4, &one)]),
            publishers("b.toml", vec![acme(4, &two)]),
        ]),
        [problem(
            "publishers.acme",
            4,
            ProblemCode::DuplicateIdentity
        )]
    );
    let invalid = validate(vec![
        publishers("a.toml", vec![acme(4, &one)]),
        publishers(
            "b.toml",
            vec![entry(4, "zoo", table(vec![keys(5, &[&two, &one])]))],
        ),
    ])
    .unwrap_err();
    let shared = invalid.files.first().unwrap().1.iter().next().unwrap();
    assert_eq!(shared.code, ProblemCode::DuplicateKey);
    assert_eq!(shared.position.unwrap().line, 6);
    assert_eq!(shared.setting.as_deref(), Some("publishers.zoo.keys"));
    assert!(shared.message.contains("the publisher `acme` has already"));
    // One publisher may not list a key twice either.
    assert_eq!(
        found(vec![publishers(
            "a.toml",
            vec![entry(4, "acme", table(vec![keys(5, &[&one, &one])]))]
        )]),
        [problem(
            "publishers.acme.keys",
            5,
            ProblemCode::InvalidValue
        )]
    );
}

#[test]
fn a_key_of_an_admin_may_be_a_publishers_too() {
    // They are trusted for different things, and the signatures have different namespaces.
    assert!(
        validate(vec![publishers(
            "p.toml",
            vec![entry(
                4,
                "ana",
                table(vec![keys(5, &[&key(1).to_string()])])
            )]
        )])
        .is_ok()
    );
}
