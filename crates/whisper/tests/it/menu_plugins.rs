//! Plugins that add entries to the menus of the default theme (specs/034-navigation-menus US6, SC-010).

use testkit::packages::Package;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, add_to, commit_files, test_site};
use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::menu_pages::{change, links, serve};
use crate::proposals::{ContentResolved, RequestReceived, ending, plugin};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// The owner's menu, in the header alone.
const MENU: &str = "
[menus]
main = [{ item = \"pages/about\" }, { label = \"More\", below = [{ item = \"pages/team\" }] }]

[menu_locations]
primary = \"main\"
";
const OWN: [&str; 2] = ["About /about/", "Team /about/team/"];

/// What each of two plugins does.
const DOES: [&str; 3] = ["proposes", "is refused", "fails"];

/// An entry `label` for the end `at` of `location`, on the pages of `when`.
fn entry(location: &str, at: &str, label: &str, when: &str) -> String {
    format!(
        r#"{{"menu":"{location}","at":"{at}","entry":{{"label":"{label}","address":"/{label}/"}},"when":{{{when}}}}}"#
    )
}

/// The plugin `id` that wants an entry at both ends of the header, and does what `does` says.
fn doing(id: &str, does: &str) -> Package {
    let name = id.replace('/', "-");
    let mut all = ["start", "end"].map(|at| entry("primary", at, &format!("{name}-{at}"), ""));
    if does == "is refused" {
        all = all.map(|one| one.replace("\"address\":\"/", "\"address\":\"javascript:"));
    }
    let end = if does == "fails" { "unreachable" } else { "" };
    let all = all.each_ref().map(|one| (RequestReceived, one.as_str()));
    ending(id, &all, end)
}

/// The test site with `menus`, `plugins`, and the default theme or its child `shown`.
fn site(menus: &str, plugins: &[(&str, Package)], shown: Option<&str>) -> Site {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    add_to(&site);
    change(&site, |settings| format!("{settings}{menus}"));
    let trusted = publishers(&[("acme", &acme())]);
    let grants = plugins.iter().map(|(id, _)| {
        format!(
            "\n[grants.\"{id}\"]\ncapabilities = [\"observe-requests\", \"propose-responses\"]\n"
        )
    });
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n{}",
        grants.collect::<String>()
    );
    for (id, package) in plugins {
        commit(&site, id, package);
    }
    let files = [
        ("policy/acme.toml", trusted.as_bytes()),
        ("policy/acme-grants.toml", grants.as_bytes()),
    ];
    site.commit("main", &files);
    if let Some(more) = shown {
        let needs = "host_interface = \"^0.3.11\"";
        let child = child(more).manifest_with("host_interface = \"^0.3.10\"", needs);
        show(&site, child);
    }
    site
}

fn development(site: &Site) -> Serving {
    assert_status(&site.pull(&[]), 0);
    Serving::start(site, &["--development"])
}

/// The links of the menu in the header of `address`, and what a developer is told of the proposals.
fn header(server: &Serving, address: &str) -> (Vec<String>, String) {
    let reply = server.get(address);
    let told = reply.header("x-whisper-proposals").unwrap_or_default();
    let shown = links(&reply.text(), "menu").unwrap_or_default();
    (shown, told.to_owned())
}

/// SC-010 for the first plugin that does what `first` says, with each that the second can do.
fn combined(first: &str) {
    for second in DOES {
        let plugins = [
            ("acme/a", doing("acme/a", first)),
            ("acme/b", doing("acme/b", second)),
        ];
        let site = site(MENU, &plugins, None);
        let server = development(&site);
        let proposing = |at: &str| {
            let both = [("acme-a", first), ("acme-b", second)].into_iter();
            let proposing = both.filter(|(_, does)| *does == "proposes");
            let lines = proposing.map(|(id, _)| format!("{id}-{at} /{id}-{at}/"));
            lines.collect::<Vec<_>>()
        };
        let own = OWN.map(str::to_owned).to_vec();
        let expected = [proposing("start"), own, proposing("end")].concat();
        for address in ["/", "/category/boats/", "/nothing/", "/search/?q=one"] {
            let (shown, told) = header(&server, address);
            assert_eq!(shown, expected, "{first}, {second}: {address}");
            for (id, does) in [("acme/a", first), ("acme/b", second)] {
                let applied = told.matches(&format!("{id} menu primary applied")).count();
                let refused = told.matches(&format!("{id} refused:address 2x")).count();
                let wanted = match does {
                    "proposes" => (2, 0),
                    "is refused" => (0, 1),
                    _ => (0, 0),
                };
                assert_eq!((applied, refused), wanted, "{first}, {second}: {told}");
            }
        }
    }
}

#[test]
fn beside_a_plugin_that_proposes_the_owners_entries_stay() {
    combined("proposes");
}

#[test]
fn beside_a_plugin_that_is_refused_the_owners_entries_stay() {
    combined("is refused");
}

#[test]
fn beside_a_plugin_that_fails_the_owners_entries_stay() {
    combined("fails");
}

/// FR-024, FR-025, FR-028: with only the entries of plugins, there is a menu in the header, and the links in the
/// footer stay.
#[test]
fn without_a_menu_the_entries_of_plugins_are_shown_beside_what_the_theme_has() {
    let all = [
        entry("primary", "end", "about", ""),
        entry("footer", "start", "help", r#""kinds":["page"]"#),
        entry("footer", "end", "team", r#""path":"/about/team/""#),
        entry("side", "end", "never", ""),
    ];
    let all = all.each_ref().map(|one| (ContentResolved, one.as_str()));
    let site = site(
        "\n# No menus.\n",
        &[("acme/a", plugin("acme/a", &all))],
        None,
    );
    let server = development(&site);
    let pages = [
        ("/about/", "*about /about/", &["help /help/"][..]),
        (
            "/about/team/",
            "about /about/",
            &["help /help/", "team /team/"],
        ),
        ("/2026/12/17/first/", "about /about/", &[]),
    ];
    for (address, menu, foot) in pages {
        let page = server.get(address).text();
        assert_eq!(
            links(&page, "menu").unwrap_or_default(),
            [menu],
            "{address}"
        );
        assert_eq!(links(&page, "foot").unwrap_or_default(), foot, "{address}");
        let site = links(&page, "site").unwrap_or_default();
        assert!(
            site.iter().any(|line| line == "Recipes /recipes/"),
            "{site:?}"
        );
    }
    let (_, told) = header(&server, "/2026/12/17/first/");
    assert_eq!(
        told,
        "acme/a menu primary applied, acme/a menu footer not-here, acme/a menu footer not-here, \
         acme/a menu side no-place"
    );
}

/// FR-035: a child says otherwise than the theme that it is of.
#[test]
fn a_theme_that_refuses_entries_shows_none() {
    let plugins = [("acme/a", doing("acme/a", "proposes"))];
    let site = site(MENU, &plugins, Some("[accepts]\nmenus = false\n"));
    let server = development(&site);
    let theme = &server.report["theme"];
    assert_eq!(
        (&theme["id"], &theme["state"]),
        (&CHILD.into(), &"active".into())
    );
    let (shown, told) = header(&server, "/");
    assert_eq!(shown, OWN);
    assert_eq!(
        told,
        "acme/a menu primary discarded, acme/a menu primary discarded"
    );
}

/// FR-037: a built-in page has the menu of the owner and nothing of plugins.
#[test]
fn a_built_in_page_has_no_entries_of_plugins() {
    let plugins = [("acme/a", doing("acme/a", "proposes"))];
    let site = site(MENU, &plugins, None);
    change(&site, |settings| {
        settings.replace(&format!("theme = \"{DEFAULT}\"\n"), "")
    });
    let server = serve(&site);
    assert_eq!(server.report["theme"]["state"], "none");
    let page = server.get("/2026/12/17/first/").text();
    assert!(page.contains("<nav aria-label=\"Main\">"), "{page}");
    assert!(page.contains(">Team</a>"), "{page}");
    assert!(!page.contains("acme-a"), "{page}");
}
