//! Process tests that an extension learns only of its own settings, and only with the grant
//! (specs/029-extension-configuration US3).

use domain::extension::Need;

use crate::callers::SHOP;
use crate::extension_load;
use crate::serving::Serving;
use crate::settings::{SHARED, plugin, site, write};

const DAYS: &str = "[settings.days]\ntype = \"integer\"\ndefault = 14\n";

/// Scenarios 1 and 3: a module imports only a function that reads, and no name is a way out of its own
/// settings. That there is no other function is kept by the list of the host interface.
#[test]
fn no_name_leads_to_the_settings_of_another() {
    let names = [
        "note",
        "acme/other",
        "acme/other/note",
        "../other/note",
        "../other/settings.toml",
        "settings/acme/other/settings.toml",
        "settings.note",
        "",
        "NOTE",
        "days",
    ];
    let hostile = plugin("acme/shop", DAYS, Need::Required, &names);
    let other = plugin(
        "acme/other",
        "[settings.note]\ntype = \"text\"\n",
        Need::Required,
        &["note"],
    );
    let site = site(
        &[("acme/shop", &hostile), ("acme/other", &other)],
        &[
            (SHARED, "days = 30\n"),
            ("settings/acme/other/settings.toml", "note = \"private\"\n"),
        ],
    );
    let server = Serving::start(&site, &[]);
    let log = server.log_with(&["private", "days=30"]);
    let of = |id: &str| -> Vec<_> {
        let lines = log
            .lines()
            .filter(|line| line.contains(id) && line.contains('='));
        lines.collect()
    };
    let read: Vec<_> = of("acme/shop")
        .into_iter()
        .filter(|line| line.contains("days=30"))
        .collect();
    assert_eq!(read.len(), 1, "{log}");
    assert!(!of("acme/shop").concat().contains("private"), "{log}");
    assert_eq!(log.matches("private").count(), 1, "{log}");
}

/// Scenario 2, and the edge cases of settings without the grant.
#[test]
fn without_the_grant_reading_is_denied_and_counted() {
    let optional = plugin("acme/shop", DAYS, Need::Optional, &["days"]);
    let required = plugin("acme/other", DAYS, Need::Required, &["days"]);
    let site = extension_load::site(&[("acme/shop", &optional), ("acme/other", &required)]);
    let grants = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
                  capabilities = [\"log\", \"serve-endpoints\"]\n";
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    write(&site, &[(SHARED, "days = 30\n")]);
    let server = Serving::start(&site, &[]);
    let extensions = &server.report["extensions"];
    let refused = extensions["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 1, "{extensions}");
    assert_eq!(refused[0]["path"], "extensions/acme/other");
    assert_eq!(refused[0]["reason"], "capability-not-granted");
    let _ = server.get(&format!("{SHOP}look"));
    // It is told that it was denied, and gets no default that hides it.
    let log = server.log_with(&["days=-2", "was denied a capability"]);
    assert!(log.contains("days=-2"), "{log}");
    assert!(
        !log.contains("days=14") && !log.contains("days=30"),
        "{log}"
    );
    let denied = log
        .lines()
        .find(|line| line.contains("was denied a capability"));
    assert!(denied.unwrap().contains("read-settings"), "{log}");
}
