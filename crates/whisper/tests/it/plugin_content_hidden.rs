//! Process tests that a plugin learns nothing of what visitors do not see
//! (specs/038-sitemaps-discovery FR-033, SC-013).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::PathBuf;

use crate::extensions::Shop;
use crate::plugin_content::{ASKED, LANGUAGES, at, serving};
use crate::sdk_serve::{built, files_of};
use crate::theme_parity::example;

/// The site of the fixtures in the folder `name`, with `files` beside its own, and without the post that is
/// scheduled.
fn example_with(shop: &Shop, name: &str, files: &[(&str, String)]) -> PathBuf {
    let folder = shop.work().join(name);
    let own = files_of(&example()).into_iter();
    let own = own.filter(|(path, _)| !path.ends_with("/later.md"));
    let more = files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), text.clone().into_bytes()));
    for (path, bytes) in own.chain(more) {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    folder
}

/// A file of content with `status`, whose words those of the site have too.
fn text(status: &str, more: &str) -> String {
    format!(
        "+++\ntitle = \"The merger\"\nauthor = \"bo\"\nstatus = \"{status}\"\ndate = 2026-12-01T00:00:00Z\n{more}+++\n\
         The merger is hot\n"
    )
}

/// What visitors do not see changes no byte that a plugin gets, at an endpoint or on a page.
#[test]
fn a_plugin_gets_the_same_with_hidden_items_and_without() {
    let shop = Shop::new();
    let hidden = [
        ("content/posts/draft.md", text("draft", "")),
        ("content/posts/private.md", text("private", "")),
        (
            "content/posts/2026/later.md",
            text("scheduled", "").replace("2026-12-01", "2999-12-01"),
        ),
        (
            "content/recipes/secret.md",
            text("draft", "[fields]\nservings = 9\n"),
        ),
        ("content/pages/plan.md", text("private", "")),
        (
            "content/pages/below.md",
            text("published", "parent = \"plan\"\n"),
        ),
    ];
    let open = [("content/posts/open.md", text("published", ""))];
    let sites = [
        example_with(&shop, "without", &[]),
        example_with(&shop, "hidden", &hidden),
        example_with(&shop, "open", &open),
    ];
    let package = built(LANGUAGES[0], "content");
    let told = sites.map(|folder| {
        let (_site, server) = serving(&folder, &package, true);
        let answers = ASKED.map(|what| at(&server, what));
        let pages = ["/", "/recipes/soup/", "/plan/"].map(|path| server.get(path));
        let pages = pages.map(|page| (page.status, page.body));
        (answers, pages)
    });
    let [without, hidden, open] = told;
    assert_eq!(hidden, without);
    // The comparison sees a visible one.
    assert_ne!(open, without);
    // What is hidden, and what is not there, is the same.
    let of = |what| {
        let index = ASKED.iter().position(|asked| *asked == what);
        index.map(|index| &without.0[index])
    };
    assert_eq!(of("hidden"), of("missing"));
    assert_eq!(of("missing"), Some(&b"null".to_vec()));
}
