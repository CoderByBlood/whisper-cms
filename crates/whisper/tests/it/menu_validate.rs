//! What an owner is told of menus that lead nowhere or are not shown (specs/034-navigation-menus
//! contracts/configuration.md; US2).

use serde_json::{Value, json};

use crate::child::validated;
use crate::default_theme::test_site;
use crate::extension_load;
use crate::menu_pages::{links, serve, site_with};
use crate::process::text;
use crate::site_repository::assert_status;

const MISSING: &str = "
[menus]
main = [
  { item = \"pages/about\", below = [{ item = \"pages/taem\" }] },
  { term = \"categories:boat\" },
]

[menu_locations]
primary = \"main\"
";

#[test]
fn missing_targets_are_errors_of_the_check_only() {
    let site = site_with(&test_site(), MISSING);
    let (words, report) = validated(&site, 78);
    let own = report["files"].as_array().unwrap().iter();
    let own = own.filter(|file| file["path"].as_str().unwrap().ends_with("site.toml"));
    let own: Vec<_> = own.collect();
    assert_eq!(own.len(), 1, "{report}");
    let problems = own[0]["problems"].as_array().unwrap();
    let told = |at: usize, name: &str| problems[at][name].clone();
    let expected = [
        (
            4,
            "unknown-item",
            "menus.main[0].below[0].item",
            "did you mean `pages/team`?",
        ),
        (
            5,
            "unknown-term",
            "menus.main[1].term",
            "did you mean `categories:boats`?",
        ),
    ];
    assert_eq!(problems.len(), expected.len(), "{report}");
    for (at, (line, code, setting, help)) in expected.into_iter().enumerate() {
        // Each is found in the file by its line, whatever comes before the menus.
        let first = problems[0]["line"].as_u64().unwrap();
        assert_eq!(told(at, "line"), json!(first + line - 4));
        let said = [told(at, "code"), told(at, "setting"), told(at, "help")];
        assert_eq!(said, [json!(code), json!(setting), json!(help)]);
        for part in [code, setting, help] {
            assert!(words.contains(part), "{part}: {words}");
        }
    }

    // The site is shown and indexed all the same, without the entries, and the log says so once.
    let server = serve(&site);
    let menu = links(&server.get("/").text(), "menu").unwrap();
    assert_eq!(menu, ["About /about/"]);
    server.get("/about/");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let warning = "a menu leads to something that is not there";
    let log = server.log_with(&[warning]);
    assert_eq!(log.matches(warning).count(), 1, "{log}");
    for place in [
        "`menus.main[0].below[0].item` (`pages/taem`)",
        "`menus.main[1].term` (`categories:boat`)",
    ] {
        assert!(log.contains(place), "{log}");
    }
    // A server that cannot listen has told it too.
    drop(server);
    let (_, errors) = extension_load::told(&site);
    assert_eq!(errors.matches(warning).count(), 1, "{errors}");
}

#[test]
fn what_is_hidden_or_shown_nowhere_is_a_notice() {
    let settings = "
[menus]
main = [{ item = \"pages/later\" }, { item = \"pages/about\" }]
spare = [{ front_page = true }]

[menu_locations]
primary = \"main\"
sidebar = \"spare\"
";
    let site = site_with(&test_site(), settings);
    let later = "---\ntitle: Later\nauthor: ana\nstatus: scheduled\ndate: 2999-01-01T00:00:00Z\n---\nLater.\n";
    site.commit("main", &[("content/pages/later.md", later.as_bytes())]);
    let (words, report) = validated(&site, 0);
    let notices = report["notices"].as_array().unwrap().iter();
    let ours = [
        "hidden-menu-entry",
        "menu-not-shown",
        "location-not-in-theme",
    ];
    let notices: Vec<&Value> = notices
        .filter(|notice| ours.contains(&notice["code"].as_str().unwrap()))
        .collect();
    let codes: Vec<_> = notices
        .iter()
        .map(|notice| notice["code"].clone())
        .collect();
    assert_eq!(codes, [ours[0], ours[2], ours[1]]);
    for part in [
        "menus.main[0].item",
        "visitors see it from 2999-01-01T00:00:00Z on",
        "menu_locations.sidebar",
        "name one of these: `footer`, `primary`",
        "the menu `spare` is shown nowhere",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
    // A server has nothing to warn of.
    let server = serve(&site);
    assert_eq!(server.get("/").status, 200);
    let shown = site.whisper(&["menu", "show"], &[], None);
    assert_status(&shown, 0);
    assert!(text(&shown.stdout).contains("spare (sidebar: not in the theme)"));
    let log = server.log();
    assert!(!log.contains("a menu leads"), "{log}");
}
