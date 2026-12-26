//! What docs/guide/extensions.md and docs/guide/themes.md say of proposals is true: their plugin and
//! their theme build and pass their tests in both languages, and their tables are those of the code
//! (specs/026-plugin-response-proposals FR-031, FR-032).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use domain::configuration::BaseAddress;
use domain::extension::Capability;
use domain::proposal::{
    AcceptanceRule, AddedHeader, Decision, ErrorStatus, Joining, Place, Proposal, ProposalKind,
    ProposalLimits, ProposalRefusal, ProposalRules,
};
use serde_json::Value;

use crate::extensions::Shop;
use crate::site::arg;
use crate::starter::{build, project};
use crate::theme_docs::{codes, column_of, write};

const PLUGINS: &str = include_str!("../../../../docs/guide/extensions.md");
const THEMES: &str = include_str!("../../../../docs/guide/themes.md");

/// The example of `docs`, of `kind`, builds in `language` and passes the documentation's test, of which
/// `passed` tells.
fn is_built_and_tested(docs: &'static str, kind: &str, language: &str, passed: &str) {
    let shop = Shop::new();
    let folder = project(&shop, kind, language);
    // What the documentation says to replace.
    for name in [
        "hello.toml",
        "hello.rs",
        "pages.toml",
        "front-page.toml",
        "menus.toml",
        "widgets.toml",
        "pages.rs",
    ] {
        let _ = fs::remove_file(folder.join("tests").join(name));
    }
    if kind == "theme" {
        fs::remove_dir_all(folder.join("templates")).unwrap();
        fs::create_dir(folder.join("templates")).unwrap();
        offer_nothing(&folder, language);
    }
    write(docs, "proposals", language, &folder);
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with(passed), "{tested}");
}

/// Takes the offered templates out of the settings of the project in `folder`.
fn offer_nothing(folder: &Path, language: &str) {
    let (name, start, end) = if language == "rust" {
        (
            "Cargo.toml",
            "[package.metadata.whispercms.templates.offers",
            "\n\n",
        )
    } else {
        ("package.json", ",\n      \"offers\": {", "\n      }")
    };
    let text = fs::read_to_string(folder.join(name)).unwrap();
    let (before, rest) = text.split_once(start).unwrap();
    let (_, after) = rest.split_once(end).unwrap();
    fs::write(folder.join(name), format!("{before}{after}")).unwrap();
}

#[test]
fn the_plugin_in_rust_is_built_and_tested() {
    is_built_and_tested(PLUGINS, "plugin", "rust", "2 tests, 0 failed\n");
}

#[test]
fn the_plugin_in_assemblyscript_is_built_and_tested() {
    is_built_and_tested(PLUGINS, "plugin", "assemblyscript", "2 tests, 0 failed\n");
}

#[test]
fn the_theme_in_rust_is_built_and_tested() {
    is_built_and_tested(THEMES, "theme", "rust", "1 test, 0 failed\n");
}

#[test]
fn the_theme_in_assemblyscript_is_built_and_tested() {
    is_built_and_tested(THEMES, "theme", "assemblyscript", "1 test, 0 failed\n");
}

/// What the first column of the table after `heading` names in code.
fn named(docs: &'static str, heading: &str) -> Vec<&'static str> {
    column_of(docs, heading, 0)
        .into_iter()
        .flat_map(codes)
        .collect()
}

/// Reads `json` as a proposal at `/a/` before the page is made, a script as if it were granted.
fn read(json: &Value) -> Result<Proposal, ProposalRefusal> {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/a/",
        made: false,
    };
    Proposal::of_a_test(json, &rules, |html| Some(html.to_owned()))
}

#[test]
fn every_kind_is_read_as_it_is_written() {
    let heading = "\n### What can be proposed\n";
    let kinds: Vec<_> = ProposalKind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(named(PLUGINS, heading), kinds);
    let written = column_of(PLUGINS, heading, 3);
    for (kind, cell) in kinds.into_iter().zip(written) {
        let json: Value = serde_json::from_str(codes(cell).next().unwrap()).unwrap();
        let proposal = read(&json).unwrap();
        assert_eq!(proposal.kind().as_str(), kind);
        assert_eq!(proposal.to_json(), json);
    }
    for cell in column_of(PLUGINS, "\nAn insertion can have **conditions**", 3) {
        let when = codes(cell).next().unwrap();
        let json = format!(r#"{{"insert":"body-end","html":"a",{when}}}"#);
        let json: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(read(&json).unwrap().to_json(), json);
    }
}

#[test]
fn the_statuses_headers_and_places_are_those_that_are_accepted() {
    let statuses: Vec<String> = ErrorStatus::all()
        .map(|one| one.get().to_string())
        .collect();
    assert_eq!(column_of(PLUGINS, "\nA **status** is one", 0), statuses);
    let heading = "\nA **header** is one";
    let names: Vec<_> = AddedHeader::names().collect();
    assert_eq!(named(PLUGINS, heading), names);
    let there = column_of(PLUGINS, heading, 2);
    for (name, there) in names.into_iter().zip(there) {
        let value = match name {
            "content-security-policy" => "img-src 'self'",
            "link" => "</a.css>; rel=preload",
            "referrer-policy" => "origin",
            "cache-control" => "no-store",
            "retry-after" => "120",
            _ => "a",
        };
        let joining = AddedHeader::new(name, value).unwrap().joining();
        let said = match joining {
            Joining::Beside => "both are sent",
            Joining::Fallback => "the theme's stays; without one, it takes the place of `no-cache`",
            Joining::Once => "the first stays",
        };
        assert!(there.starts_with(said), "{name}: {there}");
    }
    let places: Vec<_> = Place::ALL.iter().map(|place| place.as_str()).collect();
    assert_eq!(named(PLUGINS, "\nWhat is **inserted**"), places);
}

/// The names in code of the item of the list that begins with `start`.
fn listed(start: &str) -> Vec<&'static str> {
    let (_, item) = PLUGINS.split_once(start).unwrap();
    let end = item.find(". ").into_iter().chain(item.find(".\n")).min();
    codes(&item[..end.unwrap()]).collect()
}

#[test]
fn the_directives_and_relations_are_those_that_are_accepted() {
    let policy = |name: &str| AddedHeader::new("content-security-policy", name).is_ok();
    let directives = listed("\n- Directives of a policy:");
    assert!(directives.iter().all(|one| policy(one)), "{directives:?}");
    assert!(!policy("report-uri") && !policy("report-to"));
    let source = include_str!("../../../domain/src/proposal/header.rs");
    let source_has = |list: &str| {
        let (_, after) = source.split_once(&format!("const {list}: ")).unwrap();
        let (list, _) = after.split_once("];").unwrap();
        list.matches('"').count() / 2
    };
    assert_eq!(directives.len(), source_has("DIRECTIVES"));
    let hints = listed("\n- Relations of a `link` header:");
    let hints: Vec<_> = hints.into_iter().filter(|one| *one != "link").collect();
    assert_eq!(hints.len(), source_has("HINTS"));
    let entries = PLUGINS
        .split_once("`title`, and `type`. `rel` is ")
        .unwrap()
        .1;
    let entries: Vec<_> = codes(entries.split_once(".\n").unwrap().0).collect();
    assert_eq!(entries.len(), 10);
    for relation in &entries {
        let link = serde_json::json!({"rel": relation, "href": "/b/"});
        let json = serde_json::json!({"insert": "head-end", "link": link});
        assert!(read(&json).is_ok(), "{relation}");
    }
    for relation in hints.iter().chain(&entries) {
        let value = format!("</b/>; rel={relation}");
        assert!(AddedHeader::new("link", &value).is_ok(), "{relation}");
    }
    for name in listed("and `content`. The names ") {
        let meta = serde_json::json!({"name": name, "content": "a"});
        let json = serde_json::json!({"insert": "head-end", "meta": meta});
        assert_eq!(read(&json), Err(ProposalRefusal::Entry), "{name}");
    }
}

#[test]
fn the_limits_reasons_and_decisions_are_those_of_the_code() {
    let kib = |bytes: usize| format!("{} KiB", bytes >> 10);
    let limits = [
        ProposalLimits::PROPOSALS.to_string(),
        kib(ProposalLimits::INSERTION),
        kib(ProposalLimits::INSERTIONS),
        kib(ProposalLimits::INSERTIONS),
        kib(ProposalLimits::BYTES),
        ProposalLimits::ENTRIES.to_string(),
    ];
    let heading = "\n### Limits of proposals\n";
    assert_eq!(column_of(PLUGINS, heading, 1), limits);
    let heading = "\n### Refused proposals\n";
    let numbers = column_of(PLUGINS, heading, 0);
    let reasons = column_of(PLUGINS, heading, 1).into_iter().flat_map(codes);
    let documented: Vec<_> = numbers.into_iter().zip(reasons).collect();
    let reasons = ProposalRefusal::ALL.iter();
    let reasons: Vec<_> = reasons
        .map(|one| (one.number().to_string(), one.as_str()))
        .collect();
    let reasons: Vec<_> = reasons
        .iter()
        .map(|(number, name)| (number.as_str(), *name))
        .collect();
    assert_eq!(documented, reasons);
    let decisions: Vec<_> = Decision::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(
        named(PLUGINS, "\n### What becomes of a proposal\n"),
        decisions
    );
    let rules: Vec<_> = AcceptanceRule::ALL.iter().map(|rule| rule.key()).collect();
    assert_eq!(named(THEMES, "\n## What plugins propose\n"), rules);
}

/// FR-032: who grants scripts is told what they can do, wherever the capability is explained.
#[test]
fn the_right_to_add_scripts_is_explained_wherever_it_is_shown() {
    let danger = "change what visitors see and read what they enter on the page";
    let said = Capability::AddScripts.allows();
    assert!(said.contains(danger), "{said}");
    let row = PLUGINS
        .lines()
        .find(|line| line.starts_with("| `add-scripts` |"));
    assert!(row.unwrap().contains(danger));
    let policy = include_str!("../../../../docs/guide/policy.md");
    assert!(policy.contains("controls what your visitors see and can read what they enter"));
}
