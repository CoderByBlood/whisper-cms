//! Process tests that a sitemap tells nothing of what visitors do not see (specs/038-sitemaps-discovery US2).

use crate::crawling::{crawled, start};
use crate::site_repository::Site;
use crate::subscribing::{feeding, post};

const FILES: [&str; 3] = ["/sitemap.xml", "/robots.txt", "/sitemap-site-1.xml"];

/// A site with a post of `ana`, a document, a page, and `files`.
fn site(files: &[(&str, &str)]) -> Site {
    let open = [
        (
            "content/taxonomies/categories.toml",
            "[[terms]]\npath = \"water\"\nname = \"Water\"\n[[terms]]\npath = \"deals\"\nname = \"Deals\"\n"
                .to_owned(),
        ),
        ("content/posts/one.md", post(1, "One", "categories: [water]\n", "Words")),
        ("content/docs/open.md", post(2, "Open", "", "Words")),
        ("content/pages/about.md", post(2, "About", "", "Us")),
    ];
    let mut all: Vec<_> = open
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    all.extend(files);
    let types = "\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n\
                 \n[types.recipes]\nname = \"Recipes\"\n";
    feeding("", types, &all)
}

/// The status, the headers but the moment, and the body of an answer.
type Told = (u16, Vec<(String, String)>, Vec<u8>);

/// The answer at each of [`FILES`].
fn answers(site: &Site) -> Vec<Told> {
    let server = start(site);
    let told = FILES.map(|path| {
        let reply = crawled(&server, path);
        let headers = reply.headers.into_iter().filter(|(name, _)| name != "date");
        (reply.status, headers.collect(), reply.body)
    });
    told.into()
}

/// Scenarios 1 to 4: also a type, a term, and an author that only hidden items have.
#[test]
fn a_site_with_hidden_items_has_the_same_sitemap_as_the_site_without_them() {
    let without = answers(&site(&[]));
    let statuses: Vec<_> = without.iter().map(|(status, ..)| *status).collect();
    assert_eq!(statuses, [200, 200, 404]);
    let terms = "categories: [deals]\ntags: [merger]\n";
    let text = post(9, "The merger", terms, "The merger").replace("author: ana", "author: bo");
    let plain = text.replace(terms, "");
    let hidden = [
        ("content/posts/draft.md", text.replace("published", "draft")),
        (
            "content/posts/private.md",
            text.replace("published", "private"),
        ),
        (
            "content/posts/later.md",
            text.replace("published", "scheduled")
                .replace("2025-", "2999-"),
        ),
        (
            "content/docs/above.md",
            plain.replace("published", "private"),
        ),
        (
            "content/docs/below.md",
            post(9, "Below", "parent: above\n", "The merger"),
        ),
        (
            "content/recipes/soup.md",
            plain.replace("published", "draft"),
        ),
        (
            "content/pages/plan.md",
            plain.replace("published", "private"),
        ),
    ];
    let hidden = hidden.each_ref().map(|(path, text)| (*path, text.as_str()));
    assert_eq!(answers(&site(&hidden)), without);
    // The comparison sees a visible one.
    let open = [("content/posts/open.md", text.as_str())];
    assert_ne!(answers(&site(&open)), without);
}
