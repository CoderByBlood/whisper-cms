//! What visitors see of the default theme (specs/032-default-theme US1).

use std::collections::BTreeSet;

use crate::default_theme::{add_to, commit_files, shown_by_default, test_site};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// An address of each kind of page, and what its page has beside its heading.
const KINDS: [(&str, &str, &[&str]); 13] = [
    (
        "/",
        "Sea &amp; Salt",
        &[">Third</a>", "19 December 2026", "by bo", "The third one."],
    ),
    (
        "/2026/12/17/first/",
        "First",
        &[
            "17 December 2026",
            "ana",
            "/media/boat.svg",
            "The <em>first</em> one.",
            ">Boats</a>",
            ">wood</a>",
        ],
    ),
    ("/about/team/", "Team", &["Ana and Bo."]),
    ("/recipes/soup/", "Soup", &[]),
    ("/recipes/", "Recipes", &[">Soup</a>"]),
    ("/category/boats/", "Boats", &["What floats", ">First</a>"]),
    ("/tag/wood/", "wood", &[">First</a>"]),
    (
        "/topics/weather/",
        "weather",
        &[">Tides, and how to work them out</a>"],
    ),
    ("/author/ana/", "By ana", &[">First</a>"]),
    ("/2026/", "2026", &[">Third</a>"]),
    ("/2026/12/18/", "2026-12-18", &[">Second</a>"]),
    ("/search/?q=one", "Search", &["3 results for “one”"]),
    ("/nothing/", "Not found", &["the front page</a>"]),
];

/// The values of the attribute `name` in `page`.
fn values<'a>(page: &'a str, name: &str) -> BTreeSet<&'a str> {
    let start = format!(" {name}=\"");
    page.split(start.as_str())
        .skip(1)
        .filter_map(|rest| rest.split_once('"'))
        .map(|(value, _)| value)
        .collect()
}

/// FR-001, FR-005, FR-006, FR-008, and SC-004.
#[test]
fn each_kind_of_page_has_its_parts_and_loads_nothing_from_elsewhere() {
    let site = shown_by_default(&test_site());
    let server = Serving::start(&site, &[]);
    for (address, heading, parts) in KINDS {
        let page = server.get(address).text();
        assert!(
            page.contains(&format!("<h1>{heading}</h1>")),
            "{address}: {page}"
        );
        for part in parts {
            assert!(page.contains(part), "{address}: {part}: {page}");
        }
        assert_eq!(page.matches("<h1").count(), 1, "{address}: {page}");
        assert!(
            page.contains("<p class=\"site\"><a href=\"/\">Sea &amp; Salt</a></p>"),
            "{address}"
        );
        assert!(page.contains("<footer>"), "{address}");
        for loaded in values(&page, "src") {
            assert!(
                loaded.starts_with('/') && !loaded.starts_with("//"),
                "{address}: {loaded}"
            );
        }
        assert!(
            !page.contains("<style") && !page.contains(" style="),
            "{address}"
        );
    }
    // The front page with all that it loads, without the pictures of the site.
    let page = server.get("/").text();
    let assets: Vec<usize> = values(&page, "src")
        .union(&values(&page, "href"))
        .filter(|address| address.starts_with("/assets/"))
        .map(|address| {
            let reply = server.get(address);
            assert_eq!(reply.status, 200, "{address}");
            reply.body.len()
        })
        .collect();
    assert_eq!(assets.len(), 2, "{page}");
    let total = page.len() + assets.iter().sum::<usize>();
    assert!(total < 50_000, "{total}");
    let style = server.get("/assets/site.css").text();
    assert!(
        !style.contains("url(") && !style.contains("@import"),
        "{style}"
    );
}

/// The page of `/` and of a post, from the last commit of `site`.
fn pages(site: &Site) -> [String; 2] {
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(site, &[]);
    ["/", "/2026/12/17/first/"].map(|address| {
        let reply = server.get(address);
        assert_eq!(reply.status, 200, "{address}");
        reply.text()
    })
}

/// FR-002 and spec.md, *Edge Cases*: without its grants the pages are whole, and without the theme, or
/// with one that is broken, WhisperCMS shows its own.
#[test]
fn a_site_is_shown_whole_without_its_grants_and_without_the_theme() {
    let site = shown_by_default(&test_site());
    let [with, _] = pages(&site);
    let (before, links) = with.split_once("<nav aria-labelledby=\"site\">").unwrap();
    let (_, after) = links.split_once("</nav>\n").unwrap();
    let grants = "policy/whispercms-grants.toml";
    let none =
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/other\"]\ncapabilities = [\"log\"]\n";
    site.commit("main", &[(grants, none.as_bytes())]);
    let [without, post] = pages(&site);
    // Only the links to what it may no longer look up are missing.
    assert_eq!(without, [before, after].concat());
    assert!(post.contains("The <em>first</em> one."), "{post}");
    assert!(!post.contains("id=\"around\""), "{post}");

    let broken = "extensions/whispercms/default/templates/home.html";
    site.commit("main", &[(broken, b"changed")]);
    // Where the theme was served before, it stays.
    let [stays, _] = pages(&site);
    assert_eq!(stays, without);
    site.forget_served();
    for page in pages(&site) {
        assert!(!page.contains("id=\"mode\""), "{page}");
        assert!(page.contains("Sea &amp; Salt"), "{page}");
    }
}

/// On a site below a path, every page is what it is at the top, but for the addresses. The one for search engines is
/// complete, and lies below the path too.
#[test]
fn below_a_path_the_pages_differ_only_in_their_addresses() {
    let site = Site::new(ONE);
    commit_files(&site, &test_site());
    add_to(&site);
    let top = Serving::start(&site, &[]);
    let text = std::fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let below = text.replace("https://example.com/", "https://example.com/blog/");
    assert_ne!(text, below);
    let expected: Vec<String> = KINDS
        .iter()
        .map(|(address, ..)| top.get(address).text())
        .collect();
    drop(top);
    site.commit("main", &[("site.toml", below.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    for ((address, ..), expected) in KINDS.iter().zip(expected) {
        let page = server.get(&format!("/blog{address}")).text();
        for name in ["src", "href", "action"] {
            for value in values(&page, name) {
                let path = value.strip_prefix("https://example.com").unwrap_or(value);
                let ours = path.starts_with("/blog/") || value.starts_with('#');
                assert!(ours, "{address}: {name}={value}");
            }
        }
        let page = page.replace("=\"/blog/", "=\"/");
        let page = page.replace("=\"https://example.com/blog/", "=\"https://example.com/");
        assert_eq!(page, expected, "{address}");
    }
}
