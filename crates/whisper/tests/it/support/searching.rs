//! Sites that are searched, for the process tests of specs/030-site-search.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use testkit::http::Reply;

use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

/// The text of `site.toml` of a site in `language`, or in none if it is empty, with `settings` after the
/// others.
pub fn settings(language: &str, settings: &str) -> String {
    let named = format!("[site]\nlanguage = \"{language}\"\n");
    let start = if language.is_empty() {
        "[site]\n"
    } else {
        &named
    };
    site_toml(ONE).replace("[site]\n", start) + settings
}

/// A site in `language` with a post for each of `posts`, a name, a title, and a text; the first is the
/// newest.
pub fn speaking(language: &str, posts: &[(&str, &str, &str)]) -> Site {
    let site = Site::new(ONE);
    let mut files = vec![("site.toml".to_owned(), settings(language, ""))];
    files.extend((0_u8..).zip(posts).map(|(at, (name, title, body))| {
        (
            format!("content/posts/{name}.md"),
            post(28 - at, title, "", body),
        )
    }));
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    site.commit("main", &files);
    site
}

/// A post of `day` December 2025 with `title`, `fields`, and `body`.
pub fn post(day: u8, title: &str, fields: &str, body: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nauthor: ana\nstatus: published\ndate: 2025-12-{day:02}T00:00:00Z\n\
         {fields}---\n{body}\n"
    )
}

/// The addresses and titles of the results on `page`, in order.
pub fn results(page: &Reply) -> Vec<(String, String)> {
    let text = page.text();
    let parts = text.split("<h2><a href=\"").skip(1);
    parts
        .map(|rest| {
            let (address, rest) = rest.split_once("\">").unwrap();
            (
                address.to_owned(),
                rest.split_once("</a>").unwrap().0.to_owned(),
            )
        })
        .collect()
}

/// The titles of the results of `server` for `query`, in order.
pub fn titles(server: &Serving, query: &str) -> Vec<String> {
    let page = server.get(&asking(query));
    assert_eq!(page.status, 200, "{query}");
    results(&page).into_iter().map(|(_, title)| title).collect()
}

/// The address of the search for `text`, as a form of a browser sends it.
pub fn asking(text: &str) -> String {
    format!("/search/?{}", domain::search::Typed::new(text).as_form("q"))
}
