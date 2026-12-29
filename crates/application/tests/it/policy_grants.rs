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

/// `scripts = [...]` on `line`.
fn scripts(line: u32, addresses: &[&str]) -> (Key, Node) {
    let items = addresses.iter().map(|one| node(line, text(one))).collect();
    entry(line, "scripts", Value::Array(items))
}

/// specs/026-plugin-response-proposals contracts/configuration.md, *Grants*.
#[test]
fn a_grant_of_scripts_names_the_addresses_that_they_may_come_from() {
    let both = ["add-scripts", "propose-responses"];
    let entry = entry(
        4,
        "acme/stats",
        table(vec![
            capabilities(5, &both),
            scripts(6, &["https://Stats.example/js/", "https://a.example/s.js"]),
        ]),
    );
    let set = validate(vec![grants("grants.toml", vec![entry])]).unwrap();
    let of = |id: &str| {
        let sources = set.scripts(&ExtensionId::parse(id).unwrap());
        sources.iter().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(
        of("acme/stats"),
        ["https://a.example/s.js", "https://stats.example/js/"]
    );
    assert_eq!(of("acme/other"), Vec::<String>::new());
}

#[test]
fn every_problem_of_granted_scripts_is_reported_where_it_is() {
    let both = ["add-scripts", "propose-responses"];
    let good = "https://a.example/";
    let many: Vec<String> = (0..21).map(|n| format!("https://a.example/{n}/")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let one = |line: u32, id: &str, names: &[&str], list: Option<(Key, Node)>| {
        let entries = Some(capabilities(line + 1, names)).into_iter().chain(list);
        entry(line, id, table(entries.collect()))
    };
    let mixed = Value::Array(vec![
        node(33, text(good)),
        node(34, text("http://a.example/")),
    ]);
    let files = vec![grants(
        "g.toml",
        vec![
            one(4, "a/one", &both, None),
            one(7, "a/two", &["log"], Some(scripts(9, &[good]))),
            one(10, "a/three", &["add-scripts"], Some(scripts(12, &[good]))),
            one(13, "a/four", &both, Some(scripts(15, &[]))),
            one(16, "a/five", &both, Some(scripts(18, &[good, good]))),
            one(19, "a/six", &both, Some(scripts(21, &many))),
            one(22, "a/seven", &both, Some(entry(24, "scripts", text(good)))),
            one(31, "a/eight", &both, Some(entry(32, "scripts", mixed))),
        ],
    )];
    let value = ProblemCode::InvalidValue;
    assert_eq!(
        found(files),
        [
            problem("grants.a/one.capabilities", 5, value),
            problem("grants.a/two.capabilities", 8, value),
            problem("grants.a/three.capabilities", 11, value),
            problem("grants.a/four.scripts", 15, value),
            problem("grants.a/five.scripts", 18, value),
            problem("grants.a/six.scripts", 21, value),
            problem("grants.a/seven.scripts", 24, ProblemCode::WrongType),
            problem("grants.a/eight.scripts", 34, value),
        ]
    );
}

/// specs/037-media-references contracts/configuration.md, *Grants*.
#[test]
fn a_grant_of_media_names_the_hosts_that_they_may_come_from() {
    let of = |names: &[&str], list: Option<Value>| {
        let list = list.map(|list| entry(6, "media", list));
        let entries = Some(capabilities(5, names)).into_iter().chain(list);
        let one = entry(4, "a/b", table(entries.collect()));
        vec![grants("g.toml", vec![one])]
    };
    let serve = ["serve-media"];
    let hosts = |all: &[&str]| {
        let all = (7..).zip(all).map(|(line, one)| node(line, text(one)));
        Some(Value::Array(all.collect()))
    };
    let set = validate(of(&serve, hosts(&["b.example", "a.example"]))).unwrap();
    let granted = set.grants_for(&ExtensionId::parse("a/b").unwrap()).unwrap();
    let all: Vec<_> = granted.media().iter().collect();
    assert_eq!(all, ["a.example", "b.example"]);
    let other = validate(of(&serve, hosts(&["a.example"]))).unwrap();
    assert_ne!(set.fingerprint(&[]), other.fingerprint(&[]));
    let value = ProblemCode::InvalidValue;
    let many: Vec<String> = (0..21).map(|n| format!("h{n}.example")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let (names, list) = ("grants.a/b.capabilities", "grants.a/b.media");
    for (asked, given, expected) in [
        (&serve[..], None, problem(names, 5, value)),
        (&["log"], hosts(&["a.example"]), problem(names, 5, value)),
        (&serve, hosts(&[]), problem(list, 6, value)),
        (
            &serve,
            hosts(&["a.example", "*.example"]),
            problem(list, 8, value),
        ),
        (
            &serve,
            hosts(&["a.example", "a.example"]),
            problem(list, 8, value),
        ),
        (&serve, hosts(&many), problem(list, 27, value)),
        (
            &serve,
            Some(text("a.example")),
            problem(list, 6, ProblemCode::WrongType),
        ),
    ] {
        assert_eq!(found(of(asked, given.clone())), [expected], "{given:?}");
    }
}

/// `services = [...]` on `line`, with each service on the next lines.
fn services(line: u32, list: Vec<Value>) -> (Key, Node) {
    let items = (line + 1..).zip(list).map(|(line, one)| node(line, one));
    entry(line, "services", Value::Array(items.collect()))
}

/// `{ host = "<host>", <flags> }`, on `line`.
fn service(line: u32, host: &str, flags: &[(&str, bool)]) -> Value {
    let flags = flags.iter();
    let flags = flags.map(|(name, value)| entry(line, name, Value::Boolean(*value)));
    let host = std::iter::once(entry(line, "host", text(host)));
    table(host.chain(flags).collect())
}

/// specs/028-outbound-network contracts/configuration.md, *Policy*.
#[test]
fn a_grant_of_services_names_their_hosts() {
    let entry = entry(
        4,
        "acme/shop",
        table(vec![
            capabilities(5, &["call-services", "wait-for-services"]),
            services(
                6,
                vec![
                    text("api.mail.example"),
                    service(8, "pay.example:8443", &[("wait", true)]),
                    service(
                        9,
                        "mailer:8025",
                        &[("internal", true), ("encrypted", false)],
                    ),
                    service(
                        10,
                        "plain.example",
                        &[("internal", false), ("encrypted", true), ("wait", false)],
                    ),
                ],
            ),
        ]),
    );
    let set = validate(vec![grants("grants.toml", vec![entry])]).unwrap();
    let id = ExtensionId::parse("acme/shop").unwrap();
    let granted = set.grants_for(&id).unwrap().services();
    let granted: Vec<_> = granted.iter().map(ToString::to_string).collect();
    assert_eq!(
        granted,
        [
            "\"api.mail.example\"",
            "{ host = \"mailer:8025\", internal = true, encrypted = false }",
            "{ host = \"pay.example:8443\", wait = true }",
            "\"plain.example\"",
        ]
    );
}

#[test]
fn every_problem_of_granted_services_is_reported_where_it_is() {
    let call = ["call-services"];
    let good = || services(12, vec![text("a.example")]);
    let of = |names: &[&str], list: Option<(Key, Node)>| {
        let entries = Some(capabilities(11, names)).into_iter().chain(list);
        let one = entry(10, "a/b", table(entries.collect()));
        found(vec![grants("g.toml", vec![one])])
    };
    let value = ProblemCode::InvalidValue;
    let wrong = ProblemCode::WrongType;
    let all = "grants.a/b.capabilities";
    assert_eq!(of(&call, None), [problem(all, 11, value)]);
    assert_eq!(of(&["log"], Some(good())), [problem(all, 11, value)]);
    let both = ["call-services", "wait-for-services"];
    assert_eq!(of(&both, Some(good())), [problem(all, 11, value)]);
    let list = "grants.a/b.services";
    // Of an entry with another mistake, the host is not judged.
    let both = table(vec![
        entry(13, "host", text("localhost")),
        entry(13, "colour", text("red")),
    ]);
    let colour = problem(&format!("{list}.colour"), 13, ProblemCode::UnknownSetting);
    assert_eq!(of(&call, Some(services(12, vec![both]))), [colour]);
    let text_for_list = entry(
        10,
        "a/b",
        table(vec![entry(12, "services", text("a.example"))]),
    );
    let told = problems(vec![grants("g.toml", vec![text_for_list])]);
    let told = told.iter().find(|one| one.code == wrong).unwrap();
    assert!(
        told.message.contains("must be an array"),
        "{}",
        told.message
    );
    let many = (0..21).map(|n| text(&format!("s{n}.example"))).collect();
    for (what, given, line, code) in [
        ("", services(12, Vec::new()), 12, value),
        ("", services(12, many), 12, value),
        ("", entry(12, "services", text("a.example")), 12, wrong),
        ("", services(12, vec![Value::Integer(1)]), 13, wrong),
        (
            "",
            services(12, vec![text("a.example"), text("*.example")]),
            14,
            value,
        ),
        ("", services(12, vec![text("localhost")]), 13, value),
        (
            "",
            services(
                12,
                vec![text("a.example"), service(14, "a.example:443", &[])],
            ),
            14,
            value,
        ),
        (
            "",
            services(12, vec![service(13, "a.example", &[("encrypted", false)])]),
            13,
            value,
        ),
        (
            ".host",
            services(12, vec![table(Vec::new())]),
            13,
            ProblemCode::MissingSetting,
        ),
        (
            ".host",
            services(12, vec![table(vec![entry(13, "host", Value::Integer(1))])]),
            13,
            wrong,
        ),
        (
            ".wait",
            services(
                12,
                vec![table(vec![
                    entry(13, "host", text("a.example")),
                    entry(13, "wait", text("yes")),
                ])],
            ),
            13,
            wrong,
        ),
        (
            ".waits",
            services(12, vec![service(13, "a.example", &[("waits", true)])]),
            13,
            ProblemCode::UnknownSetting,
        ),
    ] {
        let expected = [problem(&format!("{list}{what}"), line, code)];
        assert_eq!(of(&call, Some(given.clone())), expected, "{given:?}");
    }
}
