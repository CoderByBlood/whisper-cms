//! Contract tests of the redirect settings of `site.toml`: `[[redirects]]` and
//! `permalinks.automatic_redirects` (specs/015-redirects research R1 and R6,
//! contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Invalid, Node, Position, Problem, Value, validate_site};
use domain::address::Address;
use domain::configuration::SiteConfiguration;
use domain::redirect::Redirects;
use support::{entry, file, replace, site, site_entries, site_table, table, text};

/// One `[[redirects]]` table from `line`, its settings on the lines after.
fn declared(line: u32, settings: Vec<(&str, Value)>) -> Node {
    Node {
        position: Position::new(line, 1),
        value: table(
            settings
                .into_iter()
                .zip(line + 1..)
                .map(|((name, value), at)| entry(at, name, value))
                .collect(),
        ),
    }
}

/// A valid site at `base` with the value `redirects` from line 20.
fn site_at(base: &str, redirects: Value) -> Result<SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    let mut settings = site_table();
    replace(
        &mut settings,
        "base_address",
        entry(4, "base_address", text(base)),
    );
    replace(&mut entries, "site", entry(2, "site", table(settings)));
    entries.push(entry(20, "redirects", redirects));
    validate_site(&file(site(), entries))
}

/// A valid site with `redirects`, the one at index `i` from line `30 + 10 * i`.
fn site_with(redirects: Vec<Vec<(&str, Value)>>) -> Result<SiteConfiguration, Invalid> {
    let nodes = redirects
        .into_iter()
        .zip((30..).step_by(10))
        .map(|(settings, line)| declared(line, settings))
        .collect();
    site_at("https://example.com/", Value::Array(nodes))
}

/// The settings `from` and `to`.
fn pair(from: &str, to: &str) -> Vec<(&'static str, Value)> {
    vec![("from", text(from)), ("to", text(to))]
}

/// [`pair`] with `below = true`.
fn below(from: &str, to: &str) -> Vec<(&'static str, Value)> {
    let mut settings = pair(from, to);
    settings.push(("below", Value::Boolean(true)));
    settings
}

fn problems(refused: Result<SiteConfiguration, Invalid>) -> Vec<Problem> {
    refused
        .unwrap_err()
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .collect()
}

/// Each problem as (code, setting, line), each checked to have help.
fn found(refused: Result<SiteConfiguration, Invalid>) -> Vec<(&'static str, String, u32)> {
    problems(refused)
        .into_iter()
        .map(|problem| {
            assert!(problem.help.is_some(), "{problem:?}");
            (
                problem.code.as_str(),
                problem.setting.unwrap(),
                problem.position.unwrap().line,
            )
        })
        .collect()
}

#[test]
fn a_site_declares_its_redirects_in_order() {
    let base = support::site_file();
    assert_eq!(
        validate_site(&base).unwrap().redirects(),
        &Redirects::default()
    );
    let mut temporary = below("/docs/v1/", "https://docs.example.net/en/");
    temporary.push(("permanent", Value::Boolean(false)));
    let site = site_with(vec![pair("/Old-Shop", "/shop/"), temporary]).unwrap();
    assert!(site.redirects().automatic());
    let [shop, docs] = site.redirects().declared() else {
        panic!("{:?}", site.redirects());
    };
    assert_eq!(shop.from(), &Address::new(["Old-Shop"]).unwrap());
    assert_eq!(
        shop.to().written(site.base_address()),
        "https://example.com/shop/"
    );
    assert!(shop.permanent() && !shop.below());
    assert!(!docs.permanent() && docs.below());
}

#[test]
fn automatic_redirects_can_be_turned_off() {
    let with = |value: Value| {
        let mut entries = site_entries();
        let settings = vec![entry(21, "automatic_redirects", value)];
        entries.push(entry(20, "permalinks", table(settings)));
        validate_site(&file(site(), entries))
    };
    assert!(!with(Value::Boolean(false)).unwrap().redirects().automatic());
    assert!(with(Value::Boolean(true)).unwrap().redirects().automatic());
    assert_eq!(
        found(with(text("no"))),
        [(
            "wrong-type",
            "permalinks.automatic_redirects".to_owned(),
            21
        )]
    );
}

#[test]
fn an_entry_of_the_wrong_shape_is_reported_at_its_place() {
    let mut unknown = pair("/a/", "/b/");
    unknown.push(("form", text("/c/")));
    let mut wrong = pair("/c/", "/d/");
    wrong.push(("permanent", text("yes")));
    let refused = site_with(vec![
        unknown,
        wrong,
        vec![("from", text("/e/"))],
        vec![("from", Value::Integer(1)), ("to", text("/f/"))],
    ]);
    assert_eq!(
        found(refused),
        [
            ("unknown-setting", "redirects[0].form".to_owned(), 33),
            ("wrong-type", "redirects[1].permanent".to_owned(), 43),
            ("missing-setting", "redirects[2].to".to_owned(), 50),
            ("wrong-type", "redirects[3].from".to_owned(), 61),
        ]
    );
    assert_eq!(
        found(site_at("https://example.com/", text("/a/"))),
        [("wrong-type", "redirects".to_owned(), 20)]
    );
    let entries = Value::Array(vec![Node {
        position: Position::new(22, 3),
        value: text("/a/"),
    }]);
    assert_eq!(
        found(site_at("https://example.com/", entries)),
        [("wrong-type", "redirects[0]".to_owned(), 22)]
    );
}

#[test]
fn addresses_are_not_read_without_a_valid_base_address() {
    let nodes = vec![declared(30, pair("/blog/a/", "/"))];
    let refused = site_at("not an address", Value::Array(nodes));
    let settings: Vec<_> = problems(refused).into_iter().map(|p| p.setting).collect();
    assert_eq!(settings, [Some("site.base_address".to_owned())]);
}

#[test]
fn each_mistake_is_reported_at_its_entry_with_help() {
    type Case = (
        Vec<(&'static str, Value)>,
        &'static str,
        &'static str,
        &'static str,
    );
    let cases: Vec<Case> = vec![
        (pair("/", "/a/"), "bad-redirect", "from", "home address"),
        (pair("old/", "/a/"), "bad-redirect", "from", "base address"),
        (
            pair("/_whisper/health", "/a/"),
            "reserved-address",
            "from",
            "server's own",
        ),
        (
            below("/_WHISPER/", "/a/"),
            "reserved-address",
            "from",
            "/_whisper/",
        ),
        (
            pair("https://other.example/", "/a/"),
            "bad-redirect",
            "from",
            "base address",
        ),
        (pair("/?p=12", "/a/"), "bad-redirect", "from", "query"),
        (
            pair("/a//b/", "/a/"),
            "bad-redirect",
            "from",
            "empty segment",
        ),
        (
            pair("/a/", "/A"),
            "bad-redirect",
            "to",
            "lead to the address",
        ),
        (below("/a/", "/a/new/"), "bad-redirect", "to", "lead below"),
        (
            below("/a/", "https://b.example/x"),
            "bad-redirect",
            "to",
            "end in `/`",
        ),
        (pair("/a/", "b"), "bad-redirect", "to", "starts with `/`"),
        (pair("/a/", "/b/#top"), "bad-redirect", "to", "query"),
        (
            pair("/a/", "http://b.example/"),
            "insecure-address",
            "to",
            "unencrypted",
        ),
        (
            pair("/a/", "ftp://b.example/"),
            "invalid-value",
            "to",
            "`https`",
        ),
        (
            pair("/a/", "https://ana:hunter2@b.example/"),
            "credential-in-address",
            "to",
            "password",
        ),
    ];
    for (settings, code, name, part) in cases {
        let shown = format!("{settings:?}");
        // After a valid one, so the entry's place is not the first.
        let refused = problems(site_with(vec![pair("/valid/", "/to/"), settings]));
        let [problem] = refused.as_slice() else {
            panic!("{shown}: {refused:?}");
        };
        assert_eq!(problem.code.as_str(), code, "{shown}");
        assert_eq!(
            problem.setting.as_deref(),
            Some(format!("redirects[1].{name}").as_str())
        );
        let line = if name == "from" { 41 } else { 42 };
        assert_eq!(problem.position.unwrap().line, line, "{shown}");
        assert!(problem.message.contains(part), "{}", problem.message);
        assert!(!problem.message.contains("hunter2"));
        assert!(problem.help.is_some(), "{shown}");
    }
}

#[test]
fn loops_and_duplicates_are_reported_with_every_redirect_in_them() {
    let messages = |redirects| -> Vec<(String, String)> {
        problems(redirects)
            .into_iter()
            .map(|problem| (problem.message, problem.help.unwrap()))
            .collect()
    };
    let looping = || site_with(vec![pair("/a/", "/b/"), pair("/B/", "/a/")]);
    assert_eq!(
        found(looping()),
        [("redirect-loop", "redirects[0]".to_owned(), 31)]
    );
    assert_eq!(
        messages(looping()),
        [(
            "`/a/` → `/B/` → `/a/` is a loop".to_owned(),
            "change or remove one of `redirects[0]`, `redirects[1]`".to_owned()
        )]
    );
    let chain = || {
        site_with(
            (0..11)
                .map(|at| pair(&format!("/r{at}/"), &format!("/r{}/", at + 1)))
                .collect(),
        )
    };
    assert_eq!(
        found(chain()),
        [("redirect-loop", "redirects[0]".to_owned(), 31)]
    );
    assert_eq!(
        messages(chain())[0].0,
        "`/r0/` goes through more than 10 redirects"
    );
    let twice = || site_with(vec![pair("/old/", "/a/"), pair("/Old", "/b/")]);
    assert_eq!(
        found(twice()),
        [("duplicate-redirect", "redirects[1].from".to_owned(), 41)]
    );
    assert_eq!(
        messages(twice())[0].0,
        "`/Old/` is also redirected by `redirects[0]`"
    );
}

#[test]
fn addresses_include_the_base_address_s_path() {
    let at = |from: &str, to: &str| {
        site_at(
            "https://example.com/blog/",
            Value::Array(vec![declared(30, pair(from, to))]),
        )
    };
    let site = at("/blog/old/", "/blog/new/").unwrap();
    assert_eq!(
        site.redirects().declared()[0].from(),
        &Address::new(["old"]).unwrap()
    );
    assert_eq!(
        found(at("/old/", "/blog/new/")),
        [("bad-redirect", "redirects[0].from".to_owned(), 31)]
    );
    let nodes = vec![
        declared(30, pair("/blog/a/", "/blog/b/")),
        declared(40, pair("/blog/b/", "/blog/a/")),
    ];
    let refused = problems(site_at("https://example.com/blog/", Value::Array(nodes)));
    assert_eq!(
        refused[0].message,
        "`/blog/a/` → `/blog/b/` → `/blog/a/` is a loop"
    );
}

#[test]
fn more_than_ten_thousand_are_refused() {
    let many = (0..=10_000)
        .map(|at| pair(&format!("/r{at}/"), "/to/"))
        .collect();
    let refused = problems(site_with(many));
    assert_eq!(refused[0].code.as_str(), "invalid-value");
    assert_eq!(refused[0].setting.as_deref(), Some("redirects"));
    assert!(refused[0].message.contains("10000"));
}

#[test]
fn near_misses_are_accepted() {
    let redirects = vec![
        pair("/a/", "/b/"),
        pair("/a/b/", "/a/"),
        below("/c/", "/"),
        pair("/c/d/", "/c2/"),
        pair("/file.pdf", "/media/file.pdf"),
        pair("https://example.com/e/", "https://other.example/?x=1#top"),
        below("/f/", "https://other.example/f/"),
    ];
    assert_eq!(
        site_with(redirects).unwrap().redirects().declared().len(),
        7
    );
}
