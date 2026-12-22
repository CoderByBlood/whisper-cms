//! Contract tests of `site.theme` in `site.toml` (specs/025-theme-runtime FR-002, data-model.md
//! `SiteConfiguration.theme`).

use application::configuration::{Invalid, Node, Position, Value, validate_site};
use domain::configuration::SiteConfiguration;
use domain::extension::PluginOrder;

use crate::support::{entry, file, site, site_entries, text};

/// A valid site whose `site.theme` is `theme`, on line 5.
fn themed(theme: Value) -> Result<SiteConfiguration, Invalid> {
    setting("theme", theme)
}

/// A valid site whose `site.<name>` is `value`, on line 5.
fn setting(name: &str, value: Value) -> Result<SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    let site_table = entries.iter_mut().find(|(key, _)| key.name == "site");
    if let Some((_, node)) = site_table
        && let Value::Table(settings) = &mut node.value
    {
        settings.push(entry(5, name, value));
    }
    validate_site(&file(site(), entries))
}

#[test]
fn a_site_may_name_its_theme() {
    let named = themed(text("acme/plain")).unwrap();
    let theme = named.theme().map(ToString::to_string);
    assert_eq!(theme.as_deref(), Some("acme/plain"));
    let none = validate_site(&file(site(), site_entries())).unwrap();
    assert_eq!(none.theme(), None);
}

#[test]
fn what_is_no_name_of_an_extension_is_refused_where_it_is_written() {
    let bad = [
        "",
        "plain",
        "acme/",
        "acme/plain/more",
        "Acme/Plain",
        "../x",
    ]
    .map(text);
    let bad = bad.into_iter().map(|value| (value, "invalid-value"));
    for (value, code) in bad.chain([(Value::Integer(1), "wrong-type")]) {
        let told = format!("{value:?}");
        let invalid = themed(value).unwrap_err();
        let problems: Vec<_> = invalid.files[0].1.iter().collect();
        assert_eq!(problems.len(), 1, "{told}");
        assert_eq!(problems[0].code.as_str(), code, "{told}");
        assert_eq!(problems[0].setting.as_deref(), Some("site.theme"));
        assert_eq!(problems[0].position.map(|at| at.line), Some(5));
    }
}

/// The list of `items`, each on a line of its own from line 10 on.
fn list(items: Vec<Value>) -> Value {
    let nodes = (10..).zip(items).map(|(line, value)| Node {
        position: Position::new(line, 1),
        value,
    });
    Value::Array(nodes.collect())
}

/// specs/026-plugin-response-proposals contracts/configuration.md.
#[test]
fn a_site_may_give_the_order_of_its_plugins() {
    let given = setting("plugin_order", list(vec![text("beta/b"), text("acme/a")])).unwrap();
    let names = given.plugin_order().names().iter().map(ToString::to_string);
    assert_eq!(names.collect::<Vec<_>>(), ["beta/b", "acme/a"]);
    for none in [
        setting("plugin_order", list(Vec::new())),
        validate_site(&file(site(), site_entries())),
    ] {
        assert_eq!(none.unwrap().plugin_order(), &PluginOrder::default());
    }
}

#[test]
fn every_problem_of_the_order_of_plugins_is_reported_where_it_is() {
    let many = (0..=PluginOrder::MAX).map(|n| text(&format!("acme/p{n}")));
    let cases = [
        (text("acme/a"), vec![(5, "wrong-type")]),
        (
            list(vec![text("acme/a"), text("plain"), Value::Integer(1)]),
            vec![(11, "invalid-value"), (12, "wrong-type")],
        ),
        (
            list(vec![text("acme/a"), text("acme/b"), text("acme/a")]),
            vec![(12, "invalid-value")],
        ),
        (list(many.collect()), vec![(1_010, "invalid-value")]),
    ];
    for (value, expected) in cases {
        let invalid = setting("plugin_order", value).unwrap_err();
        let found: Vec<_> = invalid.files[0]
            .1
            .iter()
            .map(|problem| {
                assert_eq!(problem.setting.as_deref(), Some("site.plugin_order"));
                (problem.position.unwrap().line, problem.code.as_str())
            })
            .collect();
        assert_eq!(found, expected);
    }
}
