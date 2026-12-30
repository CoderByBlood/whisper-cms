//! Contract tests of the `[html]` settings of `site.toml` (specs/016-content-rendering research
//! R8, contracts/whisper-cli.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{Invalid, Node, Position, Value, validate_site};
use domain::configuration::SiteConfiguration;
use domain::html::PermittedHtml;
use support::{entry, file, site_entries, table, text};

/// The names `names`, the one at index `i` at column `10 + i` of `line`.
fn names(line: u32, names: &[&str]) -> Value {
    let nodes = names.iter().zip(10..).map(|(name, column)| Node {
        position: Position::new(line, column),
        value: text(name),
    });
    Value::Array(nodes.collect())
}

/// A valid site whose `[html]` table, at line 20, has `settings`.
fn site_with(settings: Vec<(u32, &str, Value)>) -> Result<SiteConfiguration, Invalid> {
    let settings = settings
        .into_iter()
        .map(|(line, name, value)| entry(line, name, value))
        .collect();
    let mut entries = site_entries();
    entries.push(entry(20, "html", table(settings)));
    validate_site(&file("site.toml", entries))
}

/// A valid site with the elements `elements`, the one at index `i` at line `30 + i`.
fn elements(elements: Vec<(&str, Value)>) -> Result<SiteConfiguration, Invalid> {
    let elements = elements
        .into_iter()
        .zip(30..)
        .map(|((name, value), line)| entry(line, name, value))
        .collect();
    site_with(vec![(21, "elements", table(elements))])
}

/// Each problem as (code, setting, line, message), each checked to have help.
fn found(refused: Result<SiteConfiguration, Invalid>) -> Vec<(&'static str, String, u32, String)> {
    refused
        .unwrap_err()
        .files
        .iter()
        .flat_map(|(_, problems)| problems.iter().cloned().collect::<Vec<_>>())
        .map(|problem| {
            assert!(problem.help.is_some(), "{problem:?}");
            let line = problem.position.unwrap().line;
            (
                problem.code.as_str(),
                problem.setting.unwrap(),
                line,
                problem.message,
            )
        })
        .collect()
}

/// The only problem of `refused`, as code, setting, and line, with `part` in its message.
fn only(refused: Result<SiteConfiguration, Invalid>, part: &str) -> (&'static str, String, u32) {
    let mut found = found(refused);
    assert_eq!(found.len(), 1, "{found:?}");
    let (code, setting, line, message) = found.remove(0);
    assert!(message.contains(part), "{message}");
    (code, setting, line)
}

#[test]
fn a_site_without_the_table_permits_the_built_in_list() {
    let site = validate_site(&file("site.toml", site_entries())).unwrap();
    assert_eq!(site.html(), &PermittedHtml::built_in());
    assert_eq!(
        site_with(Vec::new()).unwrap().html(),
        &PermittedHtml::built_in()
    );
}

#[test]
fn a_site_permits_elements_and_attributes() {
    let site = site_with(vec![
        (21, "attributes", names(21, &["class"])),
        (
            22,
            "elements",
            table(vec![
                entry(23, "iframe", names(23, &["src", "width"])),
                entry(24, "p", names(24, &["style"])),
                entry(25, "nav", names(25, &[])),
            ]),
        ),
    ])
    .unwrap();
    let html = site.html();
    assert!(html.permits("iframe") && html.permits("nav"));
    assert!(html.permits_attribute("iframe", "src", "x"));
    assert!(!html.permits_attribute("iframe", "height", "1"));
    assert!(html.permits_attribute("p", "style", "color: red"));
    assert!(!html.permits_attribute("div", "style", "color: red"));
    assert!(html.permits_attribute("div", "class", "x"));
    let one = site_with(vec![(21, "attributes", names(21, &["role", "hx-target"]))]).unwrap();
    assert!(one.html().permits_attribute("div", "role", "x"));
    assert!(one.html().permits_attribute("div", "hx-target", "x"));
}

#[test]
fn what_can_never_be_permitted_is_refused_at_its_entry() {
    for (name, why) in [
        ("script", "can never be permitted"),
        ("style", "can never be permitted"),
        ("object", "can never be permitted"),
        ("svg", "is not an HTML element"),
        ("IFRAME", "must be in lowercase"),
        ("my-element", "is not an HTML element"),
        ("", "is not an HTML element"),
    ] {
        assert_eq!(
            only(
                elements(vec![("nav", names(30, &[])), (name, names(31, &[]))]),
                why
            ),
            ("invalid-value", format!("html.elements.{name}"), 31)
        );
    }
    for (name, why) in [
        ("onclick", "it runs script"),
        ("onwhatever", "it runs script"),
        ("hx-vals", "it runs script"),
        ("data-hx-on--load", "it runs script"),
        ("srcdoc", "it holds a whole document"),
        ("ping", "clicks"),
        ("http-equiv", "it changes the page"),
        ("Class", "must be 1 to 64 lowercase letters"),
        ("", "must be 1 to 64 lowercase letters"),
    ] {
        assert_eq!(
            only(elements(vec![("p", names(30, &["class", name]))]), why),
            ("invalid-value", "html.elements.p".to_owned(), 30)
        );
        let everywhere = site_with(vec![(25, "attributes", names(25, &[name]))]);
        assert_eq!(
            only(everywhere, why),
            ("invalid-value", "html.attributes".to_owned(), 25)
        );
    }
}

#[test]
fn values_of_the_wrong_type_are_refused() {
    assert_eq!(
        only(
            elements(vec![("p", text("class"))]),
            "must be an array of strings, but is a string"
        ),
        ("wrong-type", "html.elements.p".to_owned(), 30)
    );
    let number = Value::Array(vec![Node {
        position: Position::new(30, 9),
        value: Value::Integer(1),
    }]);
    assert_eq!(
        only(
            elements(vec![("p", number)]),
            "must be a string, but one is an integer"
        ),
        ("wrong-type", "html.elements.p".to_owned(), 30)
    );
    assert_eq!(
        only(
            site_with(vec![(21, "attributes", Value::Boolean(true))]),
            "array of strings"
        ),
        ("wrong-type", "html.attributes".to_owned(), 21)
    );
    let list = site_with(vec![(21, "elements", names(21, &["p"]))]).unwrap_err();
    assert!(format!("{list:?}").contains("`html.elements` must be a table"));
    let unknown = site_with(vec![(21, "element", names(21, &["p"]))]).unwrap_err();
    assert!(format!("{unknown:?}").contains("did you mean `html.elements`?"));
}

#[test]
fn every_problem_is_reported_at_once() {
    let refused = site_with(vec![
        (21, "attributes", names(21, &["onclick", "ping"])),
        (
            22,
            "elements",
            table(vec![
                entry(23, "script", names(23, &["onload"])),
                entry(24, "p", text("x")),
            ]),
        ),
    ]);
    let lines: Vec<u32> = found(refused)
        .into_iter()
        .map(|(_, _, line, _)| line)
        .collect();
    assert_eq!(lines, [21, 21, 23, 23, 24]);
}

#[test]
fn at_most_100_names_are_permitted() {
    let many: Vec<String> = (0..101).map(|n| format!("data-{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let most = many.get(..100).unwrap();
    assert!(elements(vec![("p", names(30, most))]).is_ok());
    assert!(site_with(vec![(21, "attributes", names(21, most))]).is_ok());
    assert_eq!(
        only(elements(vec![("p", names(30, &many))]), "at most 100"),
        ("invalid-value", "html.elements.p".to_owned(), 30)
    );
    assert_eq!(
        only(
            site_with(vec![(21, "attributes", names(21, &many))]),
            "at most 100"
        ),
        ("invalid-value", "html.attributes".to_owned(), 21)
    );
    // HTML has more than 100 elements that can be permitted.
    let all = "a abbr acronym address article aside audio b bdi bdo big blockquote br button canvas \
        caption center cite code col colgroup data datalist dd del details dfn dialog div dl \
        dt em fieldset figcaption figure font footer form h1 h2 h3 h4 h5 h6 header hgroup hr i \
        iframe img input ins kbd label legend li main map mark menu meter nav ol \
        optgroup option output p picture pre progress q rp rt ruby s samp search section \
        select small source span strike strong sub summary sup table tbody td textarea tfoot th \
        thead time tr track tt u ul var video wbr area";
    let all: Vec<(&str, Value)> = all
        .split_whitespace()
        .map(|n| (n, names(30, &[])))
        .collect();
    assert!(all.len() > 100);
    assert_eq!(
        only(elements(all), "at most 100"),
        ("invalid-value", "html.elements".to_owned(), 21)
    );
}
