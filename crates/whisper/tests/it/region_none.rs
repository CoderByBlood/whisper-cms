//! A site without a widget to show has the pages that it had before there were widgets
//! (specs/035-theme-regions-widgets US3).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};

use testkit::packages::Package;
use testkit::packages::modules::answering;

use crate::default_theme::{commit_files, test_site};
use crate::extension_load;
use crate::extensions::{acme, publishers};
use crate::menu_pages::{change, serve, site_with};
use crate::region_pages::EACH;
use crate::site_repository::{ONE, Site};
use crate::themes::{everything, theme};

/// A page of every kind, with the name of its file.
const PAGES: [(&str, &str); 12] = [
    ("home", "/"),
    ("home-2", "/page/2/"),
    ("page", "/about/"),
    ("page-below", "/about/team/"),
    ("landing", "/sail-with-us/"),
    ("post", "/2026/12/17/first/"),
    ("category", "/category/boats/"),
    ("type", "/recipes/"),
    ("author", "/author/ana/"),
    ("date", "/2026/"),
    ("search", "/search/?q=one"),
    ("missing", "/nothing/"),
];

/// The files with the `<body>` of each, which were made with the release before this feature, `39428e53`.
/// Since then the picture of an item has got its text, and the second post a gallery and a file, whose words count in
/// searches, so that it comes after the first there (specs/037-media-references).
fn before(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/region-none");
    folder.join(format!("{name}.html"))
}

/// The bodies of [`PAGES`] on the last commit of `site`.
fn bodies(site: &Site) -> Vec<String> {
    let server = serve(site);
    let bodies = PAGES.map(|(_, address)| {
        let page = server.get(address).text();
        page.split_once("<body>").unwrap().1.to_owned()
    });
    bodies.into()
}

#[test]
fn without_widgets_every_page_is_what_it_was() {
    let site = site_with(&test_site(), "\n");
    let expected = PAGES.map(|(name, _)| fs::read_to_string(before(name)).unwrap());
    assert_eq!(bodies(&site), expected);
    // Widgets that have nothing to show, and one in a region that the theme does not have.
    change(&site, |text| {
        let nothing = [
            "widget = \"recent-posts\", term = \"categories:boats/none\"",
            "widget = \"recent-posts\", type = \"recipes\", term = \"topics:none\"",
            "widget = \"html\", html = \"\"",
            "widget = \"menu\", menu = \"m\"",
            "widget = \"acme/shop:offers\"",
        ];
        let nothing = nothing.map(|one| format!("{{ {one} }}")).join(", ");
        format!(
            "{text}[menus]\nm = [{{ item = \"pages/gone\" }}]\n\
             [regions]\nsidebar = [{nothing}]\nfooter = [{{ widget = \"search\" }}]\n"
        )
    });
    assert_eq!(bodies(&site), expected);
}

/// FR-024: a theme that knows no regions gets nothing of them.
#[test]
fn a_theme_without_regions_shows_what_it_showed() {
    let module = answering(&[], &[&everything("page")]);
    let shown = "<!DOCTYPE html><body>{{ regions }}{{ menus }}{{ marked }}";
    let package: Package = theme(&["GET fallback"], &module)
        .with("templates/page.html", shown.as_bytes())
        .signed(&acme())
        .unwrap();
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    extension_load::commit(&site, "acme/plain", &package);
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/acme.toml", trusted.as_bytes())]);
    change(&site, |text| {
        text.replace("[site]\n", "[site]\ntheme = \"acme/plain\"\n")
    });
    let without = bodies(&site);
    change(&site, |text| format!("{text}{EACH}"));
    assert_eq!(bodies(&site), without);
}
