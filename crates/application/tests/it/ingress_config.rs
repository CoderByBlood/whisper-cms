//! Contract tests of the ingress settings of `site.toml`: `[rate_limit]` and `[[cors]]`
//! (specs/019-ingress-controller contracts/configuration.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{
    Invalid, Key, Node, Overrides, Position, Problem, ProblemCode, Value, validate_settings,
    validate_site,
};
use domain::address::Address;
use domain::configuration::SiteConfiguration;
use domain::ingress::{Permission, RateLimit};
use support::{abs, entry, file, replace, settings, site, site_entries, site_table, table, text};

const APP: &str = "https://secret.example.com";

/// A valid site with more `entries`, at `base`.
fn site_at(base: &str, more: Vec<(Key, Node)>) -> Result<SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    let mut settings = site_table();
    let address = entry(4, "base_address", text(base));
    replace(&mut settings, "base_address", address);
    replace(&mut entries, "site", entry(2, "site", table(settings)));
    entries.extend(more);
    validate_site(&file(site(), entries))
}

fn site_with(more: Vec<(Key, Node)>) -> Result<SiteConfiguration, Invalid> {
    site_at("https://example.com/", more)
}

/// A site with the settings `limit` from line 21.
fn limited(limit: Vec<(&str, Value)>) -> Result<SiteConfiguration, Invalid> {
    let settings = limit.into_iter().zip(21..);
    let settings = settings.map(|((name, value), line)| entry(line, name, value));
    site_with(vec![entry(20, "rate_limit", table(settings.collect()))])
}

/// An array of strings, one on each line from `line`.
fn list(line: u32, values: &[&str]) -> Value {
    let values = values.iter().zip(line..).map(|(value, line)| Node {
        position: Position::new(line, 1),
        value: text(value),
    });
    Value::Array(values.collect())
}

/// A `[[cors]]` table at `line`, with `path` on the next and `origins` from the third on.
fn rule(line: u32, path: &str, origins: &[&str]) -> Node {
    Node {
        position: Position::new(line, 1),
        value: table(vec![
            entry(line + 1, "path", text(path)),
            entry(line + 2, "origins", list(line + 3, origins)),
        ]),
    }
}

fn sharing(rules: Vec<Node>) -> Result<SiteConfiguration, Invalid> {
    site_with(vec![entry(30, "cors", Value::Array(rules))])
}

fn problems(refused: Result<SiteConfiguration, Invalid>) -> Vec<Problem> {
    let refused = refused.unwrap_err();
    let files = refused.files.iter();
    files
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

/// Each problem's code, setting, and line, each checked to have help and not to show a value.
fn found(refused: Result<SiteConfiguration, Invalid>) -> Vec<(ProblemCode, String, u32)> {
    problems(refused)
        .into_iter()
        .map(|problem| {
            assert!(problem.help.is_some(), "{problem:?}");
            assert!(!problem.message.contains("secret"), "{problem:?}");
            let line = problem.position.unwrap().line;
            (problem.code, problem.setting.unwrap(), line)
        })
        .collect()
}

fn at(code: ProblemCode, setting: &str, line: u32) -> (ProblemCode, String, u32) {
    (code, setting.to_owned(), line)
}

#[test]
fn a_site_without_settings_has_the_default_limit_and_no_rule() {
    let site = site_with(vec![]).unwrap();
    assert_eq!(site.rate_limit(), Some(RateLimit::default()));
    assert!(site.cors().is_empty());
    assert_eq!(
        limited(vec![]).unwrap().rate_limit(),
        Some(RateLimit::default())
    );
}

#[test]
fn a_site_sets_its_limit_or_switches_it_off() {
    let number = Value::Integer;
    let limit = |rate, burst| Some(RateLimit::new(rate, Some(burst)).unwrap());
    for (settings, expected) in [
        (vec![("requests_per_minute", number(61))], limit(61, 31)),
        (vec![("burst", number(7))], limit(1_200, 7)),
        (
            vec![("requests_per_minute", number(60)), ("burst", number(90))],
            limit(60, 90),
        ),
        (
            vec![("enabled", Value::Boolean(true)), ("burst", number(5))],
            limit(1_200, 5),
        ),
        (vec![("enabled", Value::Boolean(false))], None),
        (
            vec![("enabled", Value::Boolean(false)), ("burst", number(5))],
            None,
        ),
    ] {
        assert_eq!(limited(settings).unwrap().rate_limit(), expected);
    }
}

#[test]
fn every_problem_of_a_limit_is_reported_at_its_place() {
    let refused = limited(vec![
        ("enabled", text("no")),
        ("requests_per_minute", Value::Integer(0)),
        ("burst", Value::Integer(1_000_001)),
        ("bursts", Value::Integer(1)),
    ]);
    let wrong = problems(refused);
    let summary: Vec<_> = wrong
        .iter()
        .map(|p| (p.code, p.setting.clone().unwrap(), p.position.unwrap().line))
        .collect();
    assert_eq!(
        summary,
        [
            at(ProblemCode::WrongType, "rate_limit.enabled", 21),
            at(
                ProblemCode::InvalidValue,
                "rate_limit.requests_per_minute",
                22
            ),
            at(ProblemCode::InvalidValue, "rate_limit.burst", 23),
            at(ProblemCode::UnknownSetting, "rate_limit.bursts", 24),
        ]
    );
    assert!(wrong[1].message.contains("from 1 to 1000000"), "{wrong:?}");
    // Also when the limit is switched off, and when it is written with the wrong type.
    let off = limited(vec![
        ("enabled", Value::Boolean(false)),
        ("burst", text("many")),
    ]);
    assert_eq!(problems(off)[0].code, ProblemCode::WrongType);
    let whole = site_with(vec![entry(20, "rate_limit", Value::Integer(60))]);
    assert_eq!(problems(whole)[0].code, ProblemCode::WrongType);
}

#[test]
fn a_site_shares_paths_with_everyone_or_with_the_websites_it_names() {
    let site = sharing(vec![
        rule(40, "/media/", &[APP, "https://b.example"]),
        rule(50, "/", &["*"]),
    ])
    .unwrap();
    let permits = |segments: &[&str], origin| {
        let address = Address::new(segments).unwrap();
        site.cors().of(&address).unwrap().permits(Some(origin))
    };
    assert_eq!(permits(&["media", "a.jpg"], APP), Permission::This);
    assert_eq!(permits(&["media"], "https://c.example"), Permission::No);
    assert_eq!(permits(&["about"], APP), Permission::Everyone);
}

#[test]
fn paths_are_below_the_base_address() {
    let with = |path| {
        let rules = Value::Array(vec![rule(40, path, &["*"])]);
        site_at("https://example.com/blog/", vec![entry(30, "cors", rules)])
    };
    let site = with("/blog/media/").unwrap();
    let media = Address::new(["media"]).unwrap();
    assert_eq!(site.cors().of(&media).unwrap().path(), &media);
    assert!(with("/blog/").is_ok());
    for outside in ["/", "/media/"] {
        let path = at(ProblemCode::InvalidValue, "cors[0].path", 41);
        assert_eq!(found(with(outside)), [path], "{outside}");
    }
}

#[test]
fn every_problem_of_the_rules_is_reported_at_its_place() {
    let unfinished = Node {
        position: Position::new(80, 1),
        value: table(vec![
            entry(81, "paths", text("/")),
            entry(82, "origins", text("*")),
        ]),
    };
    let refused = sharing(vec![
        rule(40, "media", &["null", APP, "https://secret.example.com/x"]),
        rule(50, "/_Whisper/health", &["*", APP]),
        rule(
            60,
            "/a/",
            &[APP, "https://b.example", "https://Secret.example.com/"],
        ),
        rule(70, "/b/", &[]),
        unfinished,
        Node {
            position: Position::new(90, 1),
            value: text("/media/"),
        },
    ]);
    assert_eq!(
        found(refused),
        [
            at(ProblemCode::InvalidValue, "cors[0].path", 41),
            at(ProblemCode::InvalidValue, "cors[0].origins", 43),
            at(ProblemCode::InvalidValue, "cors[0].origins", 45),
            at(ProblemCode::ReservedAddress, "cors[1].path", 51),
            at(ProblemCode::InvalidValue, "cors[1].origins", 53),
            at(ProblemCode::InvalidValue, "cors[2].origins", 65),
            at(ProblemCode::InvalidValue, "cors[3].origins", 72),
            at(ProblemCode::MissingSetting, "cors[4].path", 80),
            at(ProblemCode::UnknownSetting, "cors[4].paths", 81),
            at(ProblemCode::WrongType, "cors[4].origins", 82),
            at(ProblemCode::WrongType, "cors[5]", 90),
        ]
    );
}

#[test]
fn a_path_or_origin_given_twice_names_the_first() {
    let paths = problems(sharing(vec![
        rule(40, "/a/", &["*"]),
        rule(50, "/b/", &["*"]),
        rule(60, "/A", &["*"]),
    ]));
    assert_eq!(
        paths[0].message,
        "`cors[2].path` is the same as `cors[0].path`"
    );
    assert_eq!(paths[0].position.unwrap().line, 61);
    let origins = problems(sharing(vec![rule(40, "/a/", &[APP, APP])]));
    assert_eq!(
        origins[0].message,
        "entry 2 of `cors[0].origins` is the same as entry 1"
    );
    assert_eq!(origins[0].position.unwrap().line, 44);
}

#[test]
fn there_are_at_most_a_hundred_rules_and_a_hundred_origins() {
    let rules = |count: u32| {
        let rules = (0..count).map(|n| rule(40 + 10 * n, &format!("/p{n}/"), &["*"]));
        sharing(rules.collect())
    };
    assert!(rules(100).is_ok());
    let many = at(ProblemCode::InvalidValue, "cors", 30);
    assert_eq!(found(rules(101)), [many]);
    let origins = |count: usize| {
        let origins: Vec<String> = (0..count)
            .map(|n| format!("https://a{n}.example"))
            .collect();
        let origins: Vec<&str> = origins.iter().map(String::as_str).collect();
        sharing(vec![rule(40, "/", &origins)])
    };
    assert!(origins(100).is_ok());
    let many = at(ProblemCode::InvalidValue, "cors[0].origins", 42);
    assert_eq!(found(origins(101)), [many]);
}

#[test]
fn rules_and_origins_of_another_type_are_refused() {
    let whole = site_with(vec![entry(30, "cors", text("*"))]);
    assert_eq!(found(whole), [at(ProblemCode::WrongType, "cors", 30)]);
    let number = Node {
        position: Position::new(40, 1),
        value: table(vec![
            entry(41, "path", Value::Integer(1)),
            entry(
                42,
                "origins",
                Value::Array(vec![Node {
                    position: Position::new(43, 1),
                    value: Value::Integer(1),
                }]),
            ),
        ]),
    };
    assert_eq!(
        found(sharing(vec![number])),
        [
            at(ProblemCode::WrongType, "cors[0].path", 41),
            at(ProblemCode::WrongType, "cors[0].origins", 43),
        ]
    );
}

#[test]
fn without_a_valid_base_address_rules_are_still_checked() {
    let rules = Value::Array(vec![rule(40, "anything", &["null"])]);
    let refused = site_at("example.com", vec![entry(30, "cors", rules)]);
    let settings: Vec<_> = problems(refused)
        .into_iter()
        .map(|problem| problem.setting.unwrap())
        .collect();
    assert_eq!(settings, ["site.base_address", "cors[0].origins"]);
    let rules = Value::Array(vec![rule(40, "anything", &["*"])]);
    let refused = site_at("example.com", vec![entry(30, "cors", rules)]);
    assert_eq!(problems(refused).len(), 1);
}

#[test]
fn local_settings_cannot_hold_them() {
    let entries = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
        entry(3, "rate_limit", table(vec![])),
        entry(4, "cors", Value::Array(vec![])),
    ];
    let refused =
        validate_settings(Some(&file(settings(), entries)), &Overrides::default()).unwrap_err();
    let codes: Vec<_> = refused
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().map(|problem| problem.code))
        .collect();
    assert_eq!(codes, [ProblemCode::SiteSettingInLocalSettings; 2]);
}
