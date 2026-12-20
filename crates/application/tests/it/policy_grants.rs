//! Contract tests of grants files in `validate_policy_files`
//! (specs/021-extension-sandbox-host/research.md R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;

use application::configuration::{Key, Node, Problem, ProblemCode, SourceFile, Value};
use application::policy::{GRANTS_KIND, validate_policy_files};
use domain::extension::Capability;
use domain::policy::{ExtensionId, PolicySet};

use crate::policy_publishers::{DIRECTORY, file, node, validate, with_administrator};
use crate::support::{entry, table, text};

/// `capabilities = [...]` on `line`.
fn capabilities(line: u32, names: &[&str]) -> (Key, Node) {
    let items = names.iter().map(|name| node(line, text(name))).collect();
    entry(line, "capabilities", Value::Array(items))
}

/// A grants file `name` of the table `grants` on line 3.
fn grants(name: &str, grants: Vec<(Key, Node)>) -> SourceFile {
    file(name, GRANTS_KIND, vec![entry(3, "grants", table(grants))])
}

/// The problems of the policy with `files`.
fn problems(files: Vec<SourceFile>) -> Vec<Problem> {
    let all = with_administrator(files);
    let invalid = validate_policy_files(std::path::Path::new(DIRECTORY), &all).unwrap_err();
    let files = invalid.files.iter();
    files
        .flat_map(|(_, problems)| problems.iter().cloned())
        .collect()
}

/// The setting, line, and code of each.
fn found(files: Vec<SourceFile>) -> Vec<(String, u32, ProblemCode)> {
    problems(files)
        .into_iter()
        .map(|p| (p.setting.unwrap(), p.position.unwrap().line, p.code))
        .collect()
}

fn problem(setting: &str, line: u32, code: ProblemCode) -> (String, u32, ProblemCode) {
    (setting.to_owned(), line, code)
}

fn granted(set: &PolicySet, extension: &str) -> BTreeSet<Capability> {
    set.granted(&ExtensionId::parse(extension).unwrap())
}

#[test]
fn grants_from_several_files_make_one_policy() {
    let one = |id: &str| vec![entry(4, id, table(vec![capabilities(5, &["log"])]))];
    let set = validate(vec![
        grants("grants.toml", one("acme/gallery")),
        grants("more.toml", one("zoo/map")),
    ])
    .unwrap();
    let log = BTreeSet::from([Capability::Log]);
    assert_eq!(granted(&set, "acme/gallery"), log);
    assert_eq!(granted(&set, "zoo/map"), log);
    assert_eq!(granted(&set, "acme/other"), BTreeSet::new());
}

#[test]
fn a_policy_without_grants_grants_nothing() {
    assert_eq!(validate(Vec::new()).unwrap().grants().count(), 0);
}

#[test]
fn a_file_without_grants_is_a_problem() {
    assert_eq!(
        found(vec![file("g.toml", GRANTS_KIND, Vec::new())]),
        [problem("grants", 1, ProblemCode::MissingSetting)]
    );
    assert_eq!(
        found(vec![grants("g.toml", Vec::new())]),
        [problem("grants", 3, ProblemCode::InvalidValue)]
    );
    let wrong = vec![entry(3, "grants", text("log"))];
    assert_eq!(
        found(vec![file("g.toml", GRANTS_KIND, wrong)]),
        [problem("grants", 3, ProblemCode::WrongType)]
    );
}

#[test]
fn every_problem_of_a_grant_is_reported_where_it_is() {
    let files = vec![grants(
        "g.toml",
        vec![
            entry(4, "gallery", table(vec![capabilities(5, &["log"])])),
            entry(6, "a/one", text("log")),
            entry(7, "a/two", table(Vec::new())),
            entry(8, "a/three", table(vec![capabilities(9, &[])])),
            entry(10, "a/four", table(vec![capabilities(11, &["lag"])])),
            entry(12, "a/five", table(vec![capabilities(13, &["log", "log"])])),
            entry(
                14,
                "a/six",
                table(vec![
                    capabilities(15, &["log"]),
                    entry(16, "need", text("x")),
                ]),
            ),
            entry(
                17,
                "a/seven",
                table(vec![entry(18, "capabilities", text("log"))]),
            ),
        ],
    )];
    assert_eq!(
        found(files),
        [
            problem("grants.gallery", 4, ProblemCode::InvalidValue),
            problem("grants.a/one", 6, ProblemCode::WrongType),
            problem("grants.a/two.capabilities", 7, ProblemCode::MissingSetting),
            problem("grants.a/three.capabilities", 9, ProblemCode::InvalidValue),
            problem(
                "grants.a/four.capabilities",
                11,
                ProblemCode::UnknownCapability
            ),
            problem("grants.a/five.capabilities", 13, ProblemCode::InvalidValue),
            problem("grants.a/six.need", 16, ProblemCode::UnknownSetting),
            problem("grants.a/seven.capabilities", 18, ProblemCode::WrongType),
        ]
    );
}

#[test]
fn an_unknown_capability_is_shown_with_one_like_it() {
    let of = |name: &str| {
        let entry = entry(4, "a/b", table(vec![capabilities(5, &[name])]));
        problems(vec![grants("g.toml", vec![entry])]).remove(0)
    };
    assert_eq!(of("logs").help.unwrap(), "did you mean `log`?");
    let other = of("network\u{1b}");
    assert!(other.message.contains("`network\\u{1b}`"));
    assert!(other.help.unwrap().contains("update WhisperCMS"));
}

#[test]
fn nothing_is_granted_to_every_extension() {
    for name in ["*", "acme/*"] {
        let every = vec![entry(4, name, table(vec![capabilities(5, &["log"])]))];
        let found = problems(vec![grants("g.toml", every)]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, ProblemCode::InvalidValue);
        let help = found[0].help.as_ref().unwrap();
        assert!(help.contains("each extension is named"), "{help}");
    }
}

#[test]
fn the_grants_of_an_extension_are_in_one_place() {
    let one = || {
        vec![entry(
            4,
            "acme/gallery",
            table(vec![capabilities(5, &["log"])]),
        )]
    };
    let files = vec![grants("a.toml", one()), grants("b.toml", one())];
    let found = problems(files);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, ProblemCode::DuplicateIdentity);
    assert!(found[0].file.ends_with("b.toml"));
}
