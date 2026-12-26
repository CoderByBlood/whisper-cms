//! The default theme on a site that has no menu for a place, or one that shows nothing (specs/034-navigation-menus
//! US5, FR-024, FR-025).

use crate::accessibility::elements;
use crate::default_theme::test_site;
use crate::menu_pages::{links, serve, site_with};

/// A page of each kind.
const PAGES: [&str; 8] = [
    "/",
    "/about/",
    "/about/team/",
    "/2026/12/17/first/",
    "/category/boats/",
    "/recipes/",
    "/search/?q=one",
    "/nothing/",
];

/// A menu for the location `at` whose only entry visitors do not see.
fn hidden(at: &str) -> String {
    format!(
        "\n[menus]\nmain = [{{ label = \"Soon\", below = [{{ item = \"pages/nowhere\", label = \"Gone\" }}] }}]\n\n\
         [menu_locations]\n{at} = \"main\"\n"
    )
}

/// Checks that no list and no heading of `page` is empty.
fn assert_nothing_empty(page: &str, address: &str) {
    let all = elements(page);
    for (at, one) in all.iter().enumerate() {
        let within = all.iter().filter(|inner| inner.within.last() == Some(&at));
        let empty = match one.name.as_str() {
            "ul" | "nav" | "details" => within.count() == 0,
            "h1" | "h2" | "h3" | "summary" | "li" => one.read().is_empty(),
            _ => false,
        };
        assert!(!empty, "{address}: {one:?}");
    }
}

#[test]
fn without_menus_the_header_has_none_and_the_footer_has_its_links() {
    let bare = site_with(&test_site(), "\n# No menus.\n");
    let none = site_with(&test_site(), &hidden("primary"));
    let (bare, none) = (serve(&bare), serve(&none));
    for address in PAGES {
        let page = bare.get(address).text();
        assert_eq!(links(&page, "menu"), None, "{address}");
        assert_eq!(links(&page, "foot"), None, "{address}");
        let site = links(&page, "site").unwrap_or_default();
        let plain = site.iter().map(|line| line.trim_start_matches('*'));
        let plain: Vec<_> = plain.collect();
        assert!(plain.contains(&"Recipes /recipes/"), "{address}: {plain:?}");
        assert!(plain.contains(&"About /about/"), "{address}: {plain:?}");
        assert_nothing_empty(&page, address);
        // One of which nothing can be seen is as none.
        assert_eq!(none.get(address).text(), page, "{address}");
    }
}

#[test]
fn a_menu_for_the_footer_takes_the_place_of_the_links_also_when_it_shows_nothing() {
    let small =
        "\n[menus]\nsmall = [{ item = \"pages/team\" }]\n\n[menu_locations]\nfooter = \"small\"\n";
    let shown = site_with(&test_site(), small);
    let empty = site_with(&test_site(), &hidden("footer"));
    let (shown, empty) = (serve(&shown), serve(&empty));
    for address in PAGES {
        let page = shown.get(address).text();
        assert_eq!(links(&page, "site"), None, "{address}");
        let foot = links(&page, "foot").unwrap_or_default();
        assert_eq!(foot.len(), 1, "{address}: {foot:?}");
        assert_nothing_empty(&page, address);
        let page = empty.get(address).text();
        assert_eq!(links(&page, "site"), None, "{address}");
        assert_eq!(links(&page, "foot"), None, "{address}");
        assert_nothing_empty(&page, address);
    }
    // What is around a post and below a page is still there, although one question less is asked.
    let post = shown.get("/2026/12/17/first/").text();
    let page = shown.get("/about/").text();
    assert!(
        post.contains("rel=\"next\"") || post.contains("rel=\"prev\""),
        "{post}"
    );
    assert!(page.matches("/about/team/").count() > 1, "{page}");
}
