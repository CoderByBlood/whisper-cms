//! Process tests of a site as crawlers read it (specs/038-sitemaps-discovery US1).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;

use testkit::http::ask;

use crate::crawling::{addresses, crawled, start};
use crate::site_repository::{ONE, Site, site_toml};

fn item(more: &str) -> String {
    format!(
        "---\ntitle: T\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n{more}---\nHi\n"
    )
}

/// A site at `below` with two posts, two pages, a recipe, a category, and what visitors do not see.
fn site(below: &str) -> Site {
    let base = &format!("http://localhost:8080{below}");
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("http://localhost:8080/", base)
        + "\n[types.recipes]\nname = \"Recipes\"\n\n[[redirects]]\n"
        + &format!("from = \"{below}old/\"\nto = \"{below}about/\"\n");
    let files = [
        ("site.toml", toml),
        (
            "content/posts/one.md",
            item("categories: [water]\ntags: [new]\n"),
        ),
        (
            "content/posts/two.md",
            item("updated: 2026-01-05T00:00:00Z\n"),
        ),
        (
            "content/posts/draft.md",
            item("").replace("published", "draft"),
        ),
        ("content/pages/about.md", item("")),
        ("content/pages/team.md", item("parent: about\n")),
        ("content/recipes/soup.md", item("")),
        (
            "content/taxonomies/categories.toml",
            "[[terms]]\npath = \"water\"\nname = \"Water\"\n".to_owned(),
        ),
    ];
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    site.commit("main", &files);
    site
}

/// Scenarios 1, 2, and 4 to 6: `below` is the path of the site.
fn every_address_opens(below: &str) {
    let base = format!("http://localhost:8080{below}");
    let site = site(below);
    let server = start(&site);
    let reply = crawled(&server, &format!("{below}sitemap.xml"));
    assert_eq!(reply.status, 200);
    let text = reply.text();
    let listed = addresses(&text);
    let expected: BTreeSet<_> = [
        "",
        "2026/01/02/one/",
        "2026/01/02/two/",
        "about/",
        "about/team/",
        "recipes/",
        "recipes/soup/",
        "category/water/",
        "tag/new/",
        "author/ana/",
    ]
    .map(|address| format!("{base}{address}"))
    .into();
    assert_eq!(listed.len(), expected.len(), "{text}");
    assert_eq!(listed.iter().cloned().collect::<BTreeSet<_>>(), expected);
    assert!(
        text.contains("<lastmod>2026-01-05T00:00:00Z</lastmod>"),
        "{text}"
    );
    for address in &listed {
        let path = address.strip_prefix("http://localhost:8080").unwrap();
        // Nothing leads elsewhere.
        assert_eq!(server.get(path).status, 200, "{address}");
    }
    let old = server.get(&format!("{below}wp-sitemap.xml"));
    let leads = format!("{below}sitemap.xml");
    assert_eq!(
        (old.status, old.header("location")),
        (301, Some(leads.as_str()))
    );
    let tag = format!("If-None-Match: {}", reply.header("etag").unwrap());
    let same = ask(server.address, "GET", &leads, &[&tag]).unwrap();
    assert_eq!(same.status, 304);
}

#[test]
fn a_crawler_finds_every_page_of_a_site() {
    every_address_opens("/");
}

#[test]
fn a_crawler_finds_every_page_of_a_site_below_a_path() {
    every_address_opens("/blog/");
}
