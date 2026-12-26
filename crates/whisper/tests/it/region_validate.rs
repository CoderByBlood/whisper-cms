//! What an owner is told of widgets that cannot be shown, and what a server does without them
//! (specs/035-theme-regions-widgets contracts/configuration.md; US6).

use serde_json::{Value, json};

use crate::child::validated;
use crate::extension_load;
use crate::menu_pages::serve;
use crate::region_pages::sidebar;
use crate::region_plugins::{doing, site};
use crate::site_repository::assert_status;

const WRONG: &str = "
[regions]
sidebar = [
  { widget = \"recent-posts\", term = \"categories:boat\", title = \"Wrong\" },
  { widget = \"acme/shp:offers\", title = \"Wrong\" },
  { widget = \"html\", html = \"<p onclick='a()'>Hi</p>\", title = \"Wrong\" },
  { widget = \"html\", html = \"<h2 id='beside'>Hi</h2>\", title = \"Wrong\" },
  { widget = \"search\" },
  { widget = \"acme/shop:offers\", title = \"Offers\" },
]
";

#[test]
fn what_is_wrong_is_an_error_of_the_check_only() {
    let shop = [("acme/shop", doing("acme/shop", "gives"))];
    let site = site(WRONG, &shop, &["acme/shop"]);
    let (words, report) = validated(&site, 78);
    let files = report["files"].as_array().unwrap().iter();
    let own = files.filter(|file| file["path"].as_str().unwrap().ends_with("site.toml"));
    let own: Vec<_> = own.collect();
    assert_eq!(own.len(), 1, "{report}");
    let problems = own[0]["problems"].as_array().unwrap();
    let expected = [
        (
            "unknown-term",
            "regions.sidebar[0].term",
            "did you mean `categories:boats`?",
        ),
        (
            "unknown-widget",
            "regions.sidebar[1].widget",
            "did you mean `acme/shop:offers`?",
        ),
        ("widget-html", "regions.sidebar[2].html", "remove it"),
        (
            "widget-html",
            "regions.sidebar[3].html",
            "remove every `id`",
        ),
    ];
    assert_eq!(problems.len(), expected.len(), "{report}");
    for (problem, (code, setting, help)) in problems.iter().zip(expected) {
        let said = [&problem["code"], &problem["setting"], &problem["help"]];
        assert_eq!(said, [&json!(code), &json!(setting), &json!(help)]);
        for part in [code, setting, help] {
            assert!(words.contains(part), "{part}: {words}");
        }
    }
    let named = problems[2]["message"].as_str().unwrap();
    assert!(named.contains("`onclick`"), "{named}");

    // The site is indexed and shown all the same, with every other widget, and the log says so once.
    let server = serve(&site);
    for address in ["/", "/about/"] {
        let page = server.get(address).text();
        let inner = sidebar(&page).unwrap();
        assert!(inner.contains("Rope of acme/shop"), "{inner}");
        assert!(inner.contains("<h3>Search</h3>"), "{inner}");
        assert!(!inner.contains("Wrong"), "{inner}");
    }
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let warning = "a widget cannot be shown: ";
    let log = server.log_with(&[warning]);
    assert_eq!(log.matches(warning).count(), 1, "{log}");
    for place in [
        "`regions.sidebar[0].term` (what it names is not there)",
        "`regions.sidebar[1].widget` (what it names is not there)",
        "`regions.sidebar[2].html` (its HTML is not permitted)",
    ] {
        assert!(log.contains(place), "{log}");
    }
    // A server that cannot listen has told it too.
    drop(server);
    let (_, errors) = extension_load::told(&site);
    assert_eq!(errors.matches(warning).count(), 1, "{errors}");
}

#[test]
fn what_is_hidden_or_has_no_region_is_a_notice() {
    let settings = "
[menus]
none = []

[regions]
sidebar = [{ widget = \"menu\", menu = \"none\" }, { widget = \"acme/shop:offers\" }]
footer = [{ widget = \"search\" }]
";
    let site = site(settings, &[("acme/shop", doing("acme/shop", "gives"))], &[]);
    let (words, report) = validated(&site, 0);
    let notices = report["notices"].as_array().unwrap().iter();
    let ours = |notice: &&Value| {
        let code = notice["code"].as_str().unwrap();
        ["hidden-widget", "region-not-in-theme"].contains(&code)
    };
    let codes: Vec<_> = notices
        .filter(ours)
        .map(|notice| notice["code"].clone())
        .collect();
    assert_eq!(
        codes,
        ["region-not-in-theme", "hidden-widget", "hidden-widget"]
    );
    for part in [
        "`regions.footer` has widgets",
        "place them in one of these: `sidebar`",
        "`regions.sidebar[0].widget` is `menu`, which visitors do not see: the menu shows nothing",
        "`regions.sidebar[1].widget` is `acme/shop:offers`, which visitors do not see: the site does not let its \
         plugin propose anything",
        "grant `propose-responses`",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
}
