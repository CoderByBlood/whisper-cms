//! What an entry leads to can move, and the menu follows it (specs/034-navigation-menus SC-002).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::default_theme::test_site;
use crate::menu_pages::{change, links, serve, site_with};
use crate::site_repository::Site;

const MENU: &str = "
[menus]
main = [{ item = \"pages/team\" }, { item = \"posts/first\" }, { term = \"categories:boats\" }]

[menu_locations]
primary = \"main\"
";

/// The menu of the last commit of `site`, each of whose entries leads to a page.
fn menu(site: &Site) -> Vec<String> {
    let server = serve(site);
    let lines = links(&server.get("/").text(), "menu").unwrap();
    for line in &lines {
        let (_, address) = line.rsplit_once(' ').unwrap();
        assert_eq!(server.get(address).status, 200, "{line}");
    }
    lines
}

/// Replaces `old` by `new` in the file at `path` of `site`.
fn edit(site: &Site, path: &str, old: &str, new: &str) {
    let text = fs::read_to_string(site.origin.join(path)).unwrap();
    assert!(text.contains(old), "{path}: {old}");
    site.commit("main", &[(path, text.replacen(old, new, 1).as_bytes())]);
}

#[test]
fn after_every_change_each_entry_has_the_present_title_and_leads_to_a_page() {
    let site = site_with(&test_site(), MENU);
    let settings = || fs::read(site.origin.join("site.toml")).unwrap();
    let before = settings();
    let boats = "Boats /category/boats/";
    let first = "First /2026/12/17/first/";
    assert_eq!(menu(&site), ["Team /about/team/", first, boats]);

    let team = "content/pages/team.md";
    edit(&site, team, "title: Team", "title: Crew\nslug: crew");
    assert_eq!(menu(&site), ["Crew /about/crew/", first, boats]);
    edit(&site, team, "parent: about", "parent: sail-with-us");
    let crew = "Crew /sail-with-us/crew/";
    assert_eq!(menu(&site), [crew, first, boats]);
    edit(&site, "content/posts/first.md", "2026-12-17", "2026-12-16");
    assert_eq!(menu(&site), [crew, "First /2026/12/16/first/", boats]);
    let terms = "content/taxonomies/categories.toml";
    edit(&site, terms, "name = \"Boats\"", "name = \"Ships\"");
    let ships = "Ships /category/boats/";
    assert_eq!(menu(&site), [crew, "First /2026/12/16/first/", ships]);
    assert_eq!(settings(), before);

    change(&site, |text| {
        text.replace("[permalinks]\n", "[permalinks]\nposts = \"/{slug}/\"\n")
    });
    assert_eq!(menu(&site), [crew, "First /first/", ships]);
}
