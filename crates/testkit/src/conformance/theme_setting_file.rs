//! The conformance suite of the `ThemeSettingFile` port.

use application::configuration::{NotAdded, ThemeSettingFile};
use domain::policy::ExtensionId;

use super::verdict;

/// Site configurations, each cut where the line must be, with what the line must be there.
const ADDED: [(&str, &str, &str, &str); 5] = [
    (
        "# My site\nschema = 1\n\n[site] # what visitors see\n",
        "theme = \"acme/plain\"\n",
        "title = \"A\"   # short\n\n[site.feeds]\nitems = 3\n",
        "one line must be added after `[site]`, and every other byte must stay",
    ),
    (
        "schema = 1\r\n[site]\r\n",
        "theme = \"acme/plain\"\r\n",
        "title = \"A\"\r\n",
        "the line must end as the other lines do",
    ),
    (
        "schema = 1\nnote = \"\"\"\n[site]\n\"\"\"\n[ site ]\n",
        "theme = \"acme/plain\"\n",
        "title = \"A\"\n",
        "a text that looks like the table must not be taken for it",
    ),
    (
        "schema = 1\n[site.feeds]\nitems = 3\n[site]",
        "\ntheme = \"acme/plain\"",
        "",
        "a last line without an end must stay without one",
    ),
    (
        "[other]\ntheme = \"b\"\n[site]\n",
        "theme = \"acme/plain\"\n",
        "title = \"A\"\n",
        "a setting of another table must not be taken for the one of the site",
    ),
];

/// Checks through the port only that one line is added to a valid site configuration, that nothing else
/// changes, and when it is refused.
///
/// # Errors
///
/// A message naming each part of the contract that does not hold.
pub fn check(port: &impl ThemeSettingFile) -> Result<(), String> {
    ExtensionId::parse("acme/plain")
        .or(Err("`acme/plain` must be an id".to_owned()))
        .and_then(|id| holds(|text| port.with_theme(text, &id)))
}

/// Checks `with`, which adds the line of `acme/plain` to a text.
fn holds(with: impl Fn(&str) -> Result<String, NotAdded>) -> Result<(), String> {
    let added = ADDED.map(|(before, line, after, rule)| {
        let result = with(&format!("{before}{after}"));
        (result == Ok(format!("{before}{line}{after}")), rule)
    });
    let refused = [
        (
            with("[site]\ntitle = \"A\"\ntheme = \"acme/other\"\n") == Err(NotAdded::Named),
            "a site that names a theme must be refused with Named",
        ),
        (
            with("site = { title = \"A\" }\n") == Err(NotAdded::NoTable),
            "a site that is not a table of its own must be refused with NoTable",
        ),
        (
            with("schema = 1\n") == Err(NotAdded::NoTable),
            "a text without a site must be refused with NoTable",
        ),
    ];
    verdict("ThemeSettingFile", added.into_iter().chain(refused))
}
