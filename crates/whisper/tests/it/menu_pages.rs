//! The menus of a site on the pages of the default theme (specs/034-navigation-menus US1).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::{Path, PathBuf};

use crate::accessibility::elements;
use crate::default_theme::{add_to, commit_files, test_site};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// An entry for each kind of target.
const EACH: &str = "
[menus]
main = [
  { front_page = true },
  { item = \"pages/about\" },
  { item = \"posts/first\" },
  { term = \"categories:boats\" },
  { term = \"tags:wood\" },
  { listing = \"posts\", label = \"All posts\" },
  { listing = \"recipes\" },
  { address = \"/search/?q=one\", label = \"One\" },
  { address = \"https://example.org/\", label = \"Elsewhere\" },
]

[menu_locations]
primary = \"main\"
";

/// The site in `folder` with the default theme, and `more` in its `site.toml`.
pub fn site_with(folder: &Path, more: &str) -> Site {
    let site = Site::new(ONE);
    commit_files(&site, folder);
    add_to(&site);
    change(&site, |settings| format!("{settings}{more}"));
    site
}

/// Changes the `site.toml` of `site` in its next commit.
pub fn change(site: &Site, change: impl Fn(&str) -> String) {
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let changed = change(&settings);
    assert_ne!(settings, changed);
    site.commit("main", &[("site.toml", changed.as_bytes())]);
}

/// Serves the last commit of `site`.
pub fn serve(site: &Site) -> Serving {
    assert_status(&site.pull(&[]), 0);
    Serving::start(site, &[])
}

/// The links in the navigation of `page` whose heading is `id`, a line for each: `*` for the current one,
/// its text, and its address. Nothing if there is no such navigation.
pub fn links(page: &str, id: &str) -> Option<Vec<String>> {
    let start = format!("<nav aria-labelledby=\"{id}\">");
    let (_, rest) = page.split_once(&start)?;
    let (inner, _) = rest.split_once("</nav>").unwrap();
    let found = elements(&format!("{start}{inner}</nav>"));
    let links = found.iter().filter(|one| one.name == "a").map(|one| {
        let current = one.get("aria-current").map_or("", |_| "*");
        format!("{current}{} {}", one.read(), one.get("href").unwrap())
    });
    Some(links.collect())
}

/// The site whose owner chose a front page, `welcome`, and a posts page, `news`.
fn front_page() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme/tests/front-page")
}

/// FR-009, FR-013, FR-016: every kind of page has the menu, and only marks what leads to it.
#[test]
fn every_kind_of_page_has_each_kind_of_target() {
    let site = site_with(&test_site(), EACH);
    let server = serve(&site);
    let plain = [
        "Sea &amp; Salt /",
        "About /about/",
        "First /2026/12/17/first/",
        "Boats /category/boats/",
        "wood /tag/wood/",
        "All posts /",
        "Recipes /recipes/",
        "One /search/?q=one",
        "Elsewhere https://example.org/",
    ];
    let pages: [(&str, &[usize]); 15] = [
        ("/", &[0, 5]),
        ("/page/2/", &[0, 5]),
        ("/about/", &[1]),
        ("/about/team/", &[]),
        ("/sail-with-us/", &[]),
        ("/2026/12/17/first/", &[2]),
        ("/category/boats/", &[3]),
        ("/category/boats/sails/", &[]),
        ("/tag/wood/", &[4]),
        ("/recipes/", &[6]),
        ("/recipes/soup/", &[]),
        ("/author/ana/", &[]),
        ("/2026/", &[]),
        ("/search/?q=one", &[7]),
        ("/nothing/", &[]),
    ];
    for (address, current) in pages {
        let expected: Vec<String> = plain
            .iter()
            .enumerate()
            .map(|(at, line)| {
                let mark = if current.contains(&at) { "*" } else { "" };
                format!("{mark}{line}")
            })
            .collect();
        let page = server.get(address).text();
        assert_eq!(links(&page, "menu"), Some(expected), "{address}");
    }
}

/// The locations are independent: a menu can be at both, and each of two at its own.
#[test]
fn each_location_shows_the_menu_that_it_was_given() {
    let menus = "
[menus]
main = [{ item = \"pages/about\" }, { item = \"pages/about\", label = \"Us\" }]
small = [{ address = \"mailto:ana@example.com\", label = \"Write\" }]

[menu_locations]
primary = \"main\"
footer = \"small\"
";
    let site = site_with(&test_site(), menus);
    let main = ["*About /about/", "*Us /about/"]
        .map(str::to_owned)
        .to_vec();
    let page = serve(&site).get("/about/").text();
    assert_eq!(links(&page, "menu").unwrap(), main);
    assert_eq!(
        links(&page, "foot").unwrap(),
        ["Write mailto:ana@example.com"]
    );
    // It takes the place of the links to the whole site.
    assert_eq!(links(&page, "site"), None);

    change(&site, |text| {
        text.replace("footer = \"small\"", "footer = \"main\"")
    });
    let page = serve(&site).get("/about/").text();
    assert_eq!(links(&page, "menu").unwrap(), main);
    assert_eq!(links(&page, "foot").unwrap(), main);
}

#[test]
fn labels_are_text_in_every_direction() {
    let menus = "
[menus]
main = [
  { address = \"/a/?b=1&c=\\\"2\\\"\", label = \"<b>Fish</b> & \\\"chips\\\"\" },
  { item = \"posts/right-to-left\" },
]

[menu_locations]
primary = \"main\"
";
    let site = site_with(&test_site(), menus);
    let page = serve(&site).get("/").text();
    assert!(
        page.contains("&lt;b&gt;Fish&lt;/b&gt; &amp; &quot;chips&quot;</a>"),
        "{page}"
    );
    assert!(!page.contains("<b>Fish"), "{page}");
    assert!(page.contains("من اليمين إلى اليسار</a>"), "{page}");
    assert_eq!(links(&page, "menu").unwrap().len(), 2);
}

/// What WhisperCMS makes the address of follows the base address, and what the owner wrote stays (FR-012).
#[test]
fn below_a_path_the_entries_lead_to_the_same_pages() {
    let site = site_with(&test_site(), EACH);
    change(&site, |text| {
        text.replace("https://example.com/", "https://example.com/blog/")
    });
    let server = serve(&site);
    let page = server.get("/blog/about/").text();
    let found = links(&page, "menu").unwrap();
    let expected = [
        "Sea &amp; Salt /blog/",
        "*About /blog/about/",
        "First /blog/2026/12/17/first/",
        "Boats /blog/category/boats/",
        "wood /blog/tag/wood/",
        "All posts /blog/",
        "Recipes /blog/recipes/",
        "One /search/?q=one",
        "Elsewhere https://example.org/",
    ];
    assert_eq!(found, expected);
}

/// The front page and the posts page lead to where they are now, and not to where they were.
#[test]
fn the_front_page_and_the_posts_page_lead_to_their_present_addresses() {
    let menus = "
[menus]
main = [{ front_page = true }, { item = \"pages/welcome\" }, { listing = \"posts\" }, { item = \"pages/news\" }]

[menu_locations]
primary = \"main\"
";
    let site = site_with(&front_page(), menus);
    let server = serve(&site);
    let menu = |address: &str| links(&server.get(address).text(), "menu").unwrap();
    let (front, news) = (menu("/"), menu("/news/"));
    let leads = |lines: &[String]| -> Vec<String> {
        let addresses = lines.iter().map(|line| line.rsplit_once(' ').unwrap().1);
        addresses.map(str::to_owned).collect()
    };
    assert_eq!(leads(&front), ["/", "/", "/news/", "/news/"]);
    let current = |lines: &[String]| -> Vec<bool> {
        lines.iter().map(|line| line.starts_with('*')).collect()
    };
    assert_eq!(current(&front), [true, true, false, false], "{front:?}");
    assert_eq!(current(&news), [false, false, true, true], "{news:?}");
    assert_eq!(current(&menu("/news/page/2/")), [false, false, true, true]);
}

/// FR-012: nothing is read into an address that the owner wrote.
#[test]
fn an_address_that_a_redirect_leads_away_from_is_shown_as_written() {
    let menus = "
[menus]
main = [{ address = \"/crew/\", label = \"Crew\" }]

[menu_locations]
primary = \"main\"

[[redirects]]
from = \"/crew/\"
to = \"/about/team/\"
";
    let site = site_with(&test_site(), menus);
    let server = serve(&site);
    let page = server.get("/about/team/").text();
    assert_eq!(links(&page, "menu").unwrap(), ["Crew /crew/"]);
    assert_eq!(server.get("/crew/").status, 301);
}
