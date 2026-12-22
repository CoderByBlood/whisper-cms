//! Contract tests of `site.theme` in `site.toml` (specs/025-theme-runtime FR-002, data-model.md
//! `SiteConfiguration.theme`).

use application::configuration::{Invalid, Value, validate_site};
use domain::configuration::SiteConfiguration;

use crate::support::{entry, file, site, site_entries, text};

/// A valid site whose `site.theme` is `theme`, on line 5.
fn themed(theme: Value) -> Result<SiteConfiguration, Invalid> {
    let mut entries = site_entries();
    let site_table = entries.iter_mut().find(|(key, _)| key.name == "site");
    if let Some((_, node)) = site_table
        && let Value::Table(settings) = &mut node.value
    {
        settings.push(entry(5, "theme", theme));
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
