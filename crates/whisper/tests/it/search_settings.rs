//! What the owner of a site decides of its search (specs/030-site-search US6, FR-026).

use std::path::PathBuf;

use crate::process::text;
use crate::searching::{post, settings, titles};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

const RECIPES: &str = "\n[types.recipes]\nname = \"Recipes\"\n\
    \n[fields.recipes.ingredients]\ntype = \"text\"\nlist = true\nsearchable = true\n\
    \n[fields.recipes.source]\ntype = \"text\"\n";

/// A site in English with a recipe, a post, `more` files, and `end` at the end of its settings.
fn site(end: &str, more: &[(&str, &str)]) -> Site {
    let site = Site::new(ONE);
    let toml = settings("en", &format!("{RECIPES}{end}"));
    let fields = "fields:\n  ingredients: [\"two leeks\", \"butter\"]\n  source: grandmother\n";
    let soup = post(3, "Soup", fields, "Cook it.");
    let first = post(4, "First", "", "Not a recipe, though it names butter.");
    let mut files = vec![
        ("site.toml", toml.as_str()),
        ("content/recipes/soup.md", &soup),
        ("content/posts/first.md", &first),
    ];
    files.extend(more);
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    site.commit("main", &files);
    site
}

/// Scenario 1.
#[test]
fn only_a_field_that_is_searchable_is_searched() {
    let server = Serving::start(&site("", &[]), &[]);
    assert_eq!(titles(&server, "leek"), ["Soup"]);
    assert_eq!(titles(&server, "butter").len(), 2);
    assert_eq!(titles(&server, "grandmother"), [""; 0]);
}

/// Scenario 2.
#[test]
fn a_type_that_is_left_out_is_as_before_everywhere_else() {
    let server = Serving::start(&site("\n[search]\nleave_out = [\"recipes\"]\n", &[]), &[]);
    assert_eq!(titles(&server, "leek"), [""; 0]);
    assert_eq!(titles(&server, "butter"), ["First"]);
    for address in ["/recipes/", "/recipes/soup/"] {
        let page = server.get(address);
        assert_eq!(page.status, 200, "{address}");
        assert!(page.text().contains("Soup"), "{address}");
    }
}

/// Scenario 4: each thing in the way is named with the setting, and another address is the way out.
#[test]
fn what_has_the_address_of_the_search_is_reported() {
    let page = |slug: &str| {
        format!("---\ntitle: S\nauthor: ana\nstatus: published\nslug: {slug}\n---\nx\n")
    };
    let (own, below) = (page("search"), page("old"));
    let parent = "parent: search\n---\nx";
    let below = below.replace("---\nx", parent);
    let pages = [
        ("content/pages/search.md", own.as_str()),
        ("content/pages/search/old.md", &below),
    ];
    let redirect = "\n[[redirects]]\nfrom = \"/search/new/\"\nto = \"/recipes/\"\n";
    let validated = |site: &Site, status| {
        assert_status(&site.pull(&[]), 0);
        let output = site.whisper(&["validate"], &[], None);
        assert_status(&output, status);
        text(&output.stderr)
    };
    let told = validated(&site(redirect, &pages), 78);
    for part in [
        "error[address-collision]: `/search/` is also the search page (`search.base`)\n",
        "error[reserved-address]: `/search/old/` is reserved for the search page (`search.base`)\n",
        "error[redirect-hides-content]: `/search/new/` is below the search page (`search.base`)\n",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    for file in [&["search.md"][..], &["search", "old.md"]] {
        // As this system writes paths.
        let file: PathBuf = ["content", "pages"].iter().chain(file).collect();
        let file = file.display().to_string();
        assert!(told.contains(&file), "{file}: {told}");
    }
    // A type whose items are listed there.
    let types = "\n[types.search]\nname = \"Searches\"\n";
    let told = validated(&site(types, &[]), 78);
    assert!(told.contains("search.base"), "{told}");

    let moved = format!("{redirect}\n[search]\nbase = \"find\"\n");
    assert_eq!(validated(&site(&moved, &pages), 0), "");
}

/// Scenarios 3 and 5: `search_page` has the addresses of a site that has a search, and of one that has
/// none.
#[test]
fn a_site_without_a_search_may_use_its_address() {
    let page = "---\ntitle: Ours\nauthor: ana\nstatus: published\nslug: search\n---\nOwn\n";
    let pages = [("content/pages/search.md", page)];
    let site = site("\n[search]\nenabled = false\n", &pages);
    let server = Serving::start(&site, &[]);
    let own = server.get("/search/");
    assert_eq!((own.status, own.header("x-robots-tag")), (200, None));
    assert!(own.text().contains("Own"));
    assert_eq!(server.get("/?s=butter").status, 200);
}
