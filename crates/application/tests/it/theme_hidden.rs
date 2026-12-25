//! A theme cannot see that a hidden item exists (specs/025-theme-runtime SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::LookupRefusal;

use crate::history::published;
use crate::served::ask;
use crate::themed::{asking, called, now, post, site};

/// What visitors ask for: every kind of page, and where the hidden items would be.
const REQUESTS: [&str; 26] = [
    "/",
    "/page/2/",
    "/2026/01/02/a/",
    "/2026/01/09/secret/",
    "/2026/07/09/secret/",
    "/2026/",
    "/2026/01/",
    "/2026/01/09/",
    "/author/ana/",
    "/author/ben/",
    "/tag/open/",
    "/tag/hidden/",
    "/category/news/",
    "/recipes/",
    "/recipes/secret/",
    "/recipes/soup/",
    "/about/",
    "/secret/",
    "/secret/below/",
    "/nothing/",
    "/search/?q=secret",
    "/search/?q=words",
    "/search/?q=below+OR+hidden",
    "/search/?q=hi",
    "/search/?q=news",
    "/search/page/2/?q=hot",
];

/// What a handler asks for in each of them.
const LOOKUPS: [&str; 20] = [
    r#"{"items":"post"}"#,
    r#"{"items":"post","per_page":1,"page":2}"#,
    r#"{"items":"post","bodies":true}"#,
    r#"{"items":"page"}"#,
    r#"{"items":"recipes"}"#,
    r#"{"items":"post","term":"tags:open"}"#,
    r#"{"items":"post","term":"tags:hidden"}"#,
    r#"{"items":"post","term":"categories:news"}"#,
    r#"{"items":"post","author":"ana"}"#,
    r#"{"items":"post","author":"ben"}"#,
    r#"{"items":"post","date":"2026-01-09"}"#,
    r#"{"items":"post","date":"2026-07"}"#,
    r#"{"items":"recipes","fields":[["servings",">=",1]]}"#,
    r#"{"items":"recipes","order":["servings","descending"]}"#,
    r#"{"words":"words"}"#,
    r#"{"words":"hi","term":"tags:hidden"}"#,
    r#"{"item":"/2026/01/09/secret/","body":true}"#,
    r#"{"item":"/recipes/secret/"}"#,
    r#"{"item":"/secret/"}"#,
    r#"{"item":"/secret/below/"}"#,
];

/// The requests and what was found, and the replies to lookups.
type Seen = (Vec<(String, String)>, Vec<Result<String, LookupRefusal>>);

/// Everything that a theme gets on the site of `files`.
fn seen(files: &[(&str, &str)]) -> Seen {
    let open = [
        (
            "content/taxonomies/categories.toml".to_owned(),
            "[[terms]]\npath = \"news\"\nname = \"News\"\n".to_owned(),
        ),
        (
            "content/posts/a.md".to_owned(),
            post("A", 2, "tags = [\"open\"]\ncategories = [\"news\"]", "Hi\n"),
        ),
        ("content/pages/about.md".to_owned(), published("", "Us\n")),
        (
            "content/recipes/soup.md".to_owned(),
            post("Soup", 3, "[fields]\nservings = 2", "Hot\n"),
        ),
    ];
    let mut all: Vec<(&str, &str)> = open
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    all.extend_from_slice(files);
    let served = asking(site(&all), &LOOKUPS);
    let calls = REQUESTS.iter().map(|request| {
        ask(&served, request, now()).unwrap();
        let (_, asked, found) = called(&served);
        (asked, found)
    });
    let calls = calls.collect();
    (calls, served.themes.sandbox.replies())
}

#[test]
fn a_site_with_a_hidden_item_looks_as_the_site_without_it() {
    let without = seen(&[]);
    assert_eq!(without.0.len(), REQUESTS.len());
    assert!(without.1.iter().all(Result::is_ok));
    let terms = "tags = [\"open\", \"hidden\"]\ncategories = [\"news\"]";
    let secret = post("Secret", 9, terms, "Words\n").replace("ana", "ben");
    let recipe = post("Secret", 9, "[fields]\nservings = 9", "Words\n");
    let hide = |text: &str, status: &str| {
        let text = text.replace("published", status);
        if status == "scheduled" {
            text.replace("2026-01-09", "2026-07-09")
        } else {
            text
        }
    };
    for status in ["draft", "private", "scheduled"] {
        for (path, text) in [
            ("content/posts/secret.md", &secret),
            ("content/recipes/secret.md", &recipe),
        ] {
            assert_eq!(
                seen(&[(path, &hide(text, status))]),
                without,
                "{status} {path}"
            );
        }
        let above = post("Secret", 9, "", "Words\n");
        let below = published("parent = \"secret\"", "Below\n");
        let files = [
            ("content/pages/secret.md", hide(&above, status)),
            ("content/pages/below.md", hide(&below, "draft")),
        ];
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        assert_eq!(seen(&files), without, "{status} pages");
    }
    // The comparison sees a visible one.
    assert_ne!(seen(&[("content/posts/secret.md", &secret)]), without);
}
