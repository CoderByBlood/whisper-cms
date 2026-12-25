//! Process tests of the feeds of terms, authors, and declared types (specs/031-feeds US3).

use crate::serving::Serving;
use crate::subscribing::{BASE, feeding, named, post, subscribed};

const TERMS: &str = "[[terms]]\npath = \"water\"\nname = \"The <water>\"\ndescription = \"Wet & deep\"\n\
    [[terms]]\npath = \"water/boats\"\nname = \"Boats\"\n[[terms]]\npath = \"land\"\nname = \"Land\"\n";

fn server() -> Serving {
    let by_bo = |text: String| text.replace("author: ana", "author: bo");
    let files = [
        ("content/taxonomies/categories.toml", TERMS.to_owned()),
        (
            "content/posts/sea.md",
            post(1, "Sea", "categories: [water]\n", "x"),
        ),
        (
            "content/posts/ship.md",
            by_bo(post(3, "Ship", "categories: [water/boats]\n", "x")),
        ),
        (
            "content/posts/plain.md",
            post(4, "Plain", "tags: [red]\n", "x"),
        ),
        (
            "content/recipes/soup.md",
            post(2, "Soup", "cuisine: [thai]\n", "x"),
        ),
        ("content/docs/a.md", post(2, "Start", "", "x")),
        ("content/docs/b.md", post(5, "Below", "parent: a\n", "x")),
        (
            "content/posts/hidden.md",
            post(5, "Hidden", "tags: [secret]\n", "x").replace("published", "draft"),
        ),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let types = "\n[types.recipes]\nname = \"Recipes\"\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n\
        [types.empty]\nname = \"Empty\"\n\
        [taxonomies.cuisine]\nname = \"Cuisine\"\nkinds = [\"recipes\"]\n";
    Serving::start(&feeding("", types, &files), &[])
}

#[test]
fn an_archive_has_a_feed_of_what_it_lists() {
    let server = server();
    for (page, title, summary, titles) in [
        (
            "/category/water/",
            "The <water> – Pulled",
            "Wet &amp; deep",
            &["Ship", "Sea"][..],
        ),
        (
            "/category/water/boats/",
            "Boats – Pulled",
            "Boats",
            &["Ship"],
        ),
        // A term that is defined has its page, and so its feed, before anything is in it.
        ("/category/land/", "Land – Pulled", "Land", &[]),
        ("/tag/red/", "red – Pulled", "red", &["Plain"]),
        ("/cuisine/thai/", "thai – Pulled", "thai", &["Soup"]),
        ("/author/bo/", "bo – Pulled", "bo", &["Ship"]),
        ("/author/ana/", "ana – Pulled", "ana", &["Plain", "Sea"]),
        ("/recipes/", "Recipes – Pulled", "Recipes", &["Soup"]),
        ("/docs/", "Docs – Pulled", "Docs", &["Below", "Start"]),
    ] {
        let mut identities = Vec::new();
        for ending in ["feed/", "feed/atom/"] {
            let feed = subscribed(&server.get(&format!("{page}{ending}")));
            assert_eq!(feed.about.title, title, "{page}{ending}");
            assert_eq!(feed.about.summary, summary, "{page}{ending}");
            assert_eq!(feed.about.address, format!("{BASE}{page}"));
            assert_eq!(feed.titles(), titles, "{page}{ending}");
            let known = feed.entries.into_iter().map(|entry| entry.identity);
            identities.push(known.collect::<Vec<_>>());
        }
        assert_eq!(identities[0], identities[1]);
        let addresses: Vec<_> = named(&server.get(page))
            .into_iter()
            .map(|[_, _, address]| address)
            .collect();
        let own = [format!("{page}feed/"), format!("{page}feed/atom/")];
        assert_eq!(addresses[2..], own, "{page}");
    }
    // The feed of the site has its posts alone.
    let site = subscribed(&server.get("/feed/"));
    assert_eq!(site.titles(), ["Plain", "Ship", "Sea"]);
}

#[test]
fn what_has_no_page_has_no_feed() {
    let server = server();
    for page in [
        "/category/nothing/",
        "/tag/secret/",
        "/author/nobody/",
        "/empty/",
        "/posts/",
    ] {
        for ending in ["", "feed/", "feed/atom/"] {
            let path = format!("{page}{ending}");
            assert_eq!(server.get(&path).status, 404, "{path}");
        }
    }
}
