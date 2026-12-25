//! Process tests of the search page of `whisper serve` without a theme (specs/030-site-search US1,
//! contracts/http.md).

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use testkit::http::ask;

use crate::searching::{post, results, titles};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// A site in English with posts about boats, and `settings` after the others.
fn boats(settings: &str) -> Site {
    let site = Site::new(ONE);
    let toml = crate::searching::settings("en", settings);
    let terms = "[[terms]]\npath = \"water\"\nname = \"Sailing\"\n";
    let files = [
        ("site.toml", toml),
        ("content/taxonomies/categories.toml", terms.to_owned()),
        (
            "content/posts/title.md",
            post(
                1,
                "Wooden boats",
                "excerpt: All about them.\n",
                "How to build one.",
            ),
        ),
        (
            "content/posts/text.md",
            post(
                9,
                "In the harbour",
                "",
                "There were *wooden* boats, and ![a heron](https://example.org/bird.jpg).",
            ),
        ),
        (
            "content/posts/cafe.md",
            post(3, "A cafe", "categories: [water]\n", "Nothing about water."),
        ),
        (
            "content/posts/escaped.md",
            post(4, "R&D <now>", "", "Zebra."),
        ),
        (
            "content/posts/hidden.md",
            post(5, "Wooden", "", "boats").replace("published", "draft"),
        ),
    ];
    let files = files
        .each_ref()
        .map(|(path, text)| (*path, text.as_bytes()));
    site.commit("main", &files);
    site
}

#[test]
fn a_visitor_finds_what_they_look_for() {
    let server = Serving::start(&boats(""), &[]);
    let page = server.get("/search/?q=wooden+boats");
    let text = page.text();
    assert_eq!(page.header("x-robots-tag"), Some("noindex"));
    assert_eq!(page.header("cache-control"), Some("no-store"));
    // The one with the words in its title is first, though it is older.
    let expected = [
        ("/2025/12/01/title/", "Wooden boats"),
        ("/2025/12/09/text/", "In the harbour"),
    ];
    assert_eq!(
        results(&page),
        expected.map(|(address, title)| (address.to_owned(), title.to_owned()))
    );
    for part in [
        "<title>wooden boats – Search – Pulled</title>",
        "<h1>Search</h1>",
        "2 results for “wooden boats”",
        "<p>All about them.</p>",
        "<time datetime=\"2025-12-01T00:00:00Z\">1 December 2025</time> · ana",
        "<form action=\"/search/\" role=\"search\">",
        "<label for=\"search\">",
        "value=\"wooden boats\"",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("<script"));
    // Another form of the words, the name of a category, and accents.
    assert_eq!(titles(&server, "Boat").len(), 2);
    assert_eq!(titles(&server, "sailing"), ["A cafe"]);
    // What an image shows, and not where it is.
    assert_eq!(titles(&server, "heron"), ["In the harbour"]);
    assert_eq!(titles(&server, "jpg"), [""; 0]);
    assert_eq!(titles(&server, "CAF\u{C9}"), ["A cafe"]);
    assert_eq!(
        titles(&server, "\"wooden boats\" -harbour"),
        ["Wooden boats"]
    );
}

#[test]
fn what_is_typed_and_what_is_found_are_text_and_never_html() {
    let server = Serving::start(&boats(""), &[]);
    let text = server.get("/search/?q=zebra").text();
    assert!(text.contains("R&amp;D &lt;now&gt;"), "{text}");
    assert!(text.contains("1 result for “zebra”"), "{text}");
    let text = server
        .get("/search/?q=%22%3E%3Cscript%3Ealert(1)%3C/script%3E")
        .text();
    assert!(!text.contains("<script"), "{text}");
    assert!(
        text.contains("Nothing was found for “&quot;&gt;&lt;script&gt;"),
        "{text}"
    );
}

#[test]
fn a_search_without_words_or_results_offers_the_box() {
    let server = Serving::start(&boats(""), &[]);
    for target in ["/search/", "/search/?q=", "/search/?x=boats"] {
        let page = server.get(target);
        assert_eq!((page.status, results(&page)), (200, Vec::new()), "{target}");
        assert_eq!(page.header("x-robots-tag"), Some("noindex"));
        let text = page.text();
        assert!(text.contains("<title>Search – Pulled</title>"), "{text}");
        assert!(
            text.contains("<form ") && !text.contains("role=\"status\""),
            "{text}"
        );
    }
    let page = server.get("/search/?q=airplane");
    let text = page.text();
    assert_eq!(page.status, 200);
    assert!(
        text.contains("Nothing was found for “airplane”.") && text.contains("<form "),
        "{text}"
    );
}

#[test]
fn further_pages_show_the_next_results() {
    let server = Serving::start(&boats("\n[permalinks]\nper_page = 1\n"), &[]);
    let first = server.get("/search/?q=boat").text();
    assert!(first.contains("2 results for “boat”"), "{first}");
    assert!(
        first.contains("<a href=\"/search/page/2/?q=boat\" rel=\"next\">"),
        "{first}"
    );
    let second = server.get("/search/page/2/?q=boat");
    assert_eq!(results(&second)[0].1, "In the harbour");
    let text = second.text();
    assert!(
        text.contains("<a href=\"/search/?q=boat\" rel=\"prev\">"),
        "{text}"
    );
    assert!(text.contains("Page 2 of 2"), "{text}");
    let beyond = server.get("/search/page/3/?q=boat");
    assert_eq!(
        (beyond.status, beyond.header("x-robots-tag")),
        (404, Some("noindex"))
    );
}

#[test]
fn other_ways_to_ask_lead_to_the_page_or_are_refused() {
    let server = Serving::start(&boats(""), &[]);
    let to = |target: &str| {
        let reply = server.get(target);
        (reply.status, reply.header("location").map(str::to_owned))
    };
    assert_eq!(
        to("/search?q=boats"),
        (301, Some("/search/?q=boats".to_owned()))
    );
    assert_eq!(
        to("/?s=red+boat&x=1"),
        (302, Some("/search/?q=red+boat".to_owned()))
    );
    assert_eq!(to("/?s="), (200, None));
    let head = ask(server.address, "HEAD", "/search/?q=boats", &[]).unwrap();
    assert_eq!(
        (head.status, head.header("x-robots-tag")),
        (200, Some("noindex"))
    );
    assert_eq!(head.body, b"");
    let other = ask(server.address, "POST", "/search/?q=boats", &[]).unwrap();
    assert_eq!(other.status, 405);
}

#[test]
fn only_the_front_page_and_the_search_page_have_the_box() {
    let server = Serving::start(&boats(""), &[]);
    let has_box = |target: &str| {
        server
            .get(target)
            .text()
            .contains("<form action=\"/search/\"")
    };
    assert!(has_box("/") && has_box("/search/"));
    for other in ["/2025/12/01/title/", "/category/water/", "/nothing/"] {
        assert!(!has_box(other), "{other}");
    }
    assert_eq!(server.get("/").header("x-robots-tag"), None);
}

#[test]
fn a_site_can_move_its_search_and_turn_it_off() {
    let site = boats("\n[search]\nbase = \"find\"\nleave_out = [\"posts\"]\n");
    let server = Serving::start(&site, &[]);
    assert!(server.get("/").text().contains("<form action=\"/find/\""));
    assert_eq!(results(&server.get("/find/?q=boats")), []);
    assert_eq!(server.get("/search/?q=boats").status, 404);
    let server = Serving::start(&boats("\n[search]\nenabled = false\n"), &[]);
    let off = server.get("/search/?q=boats");
    assert_eq!((off.status, off.header("x-robots-tag")), (404, None));
    let home = server.get("/?s=boats");
    assert_eq!(home.status, 200);
    assert!(!home.text().contains("<form"));
}

#[test]
fn a_server_shows_one_state_while_the_index_is_replaced() {
    let site = boats("");
    let server = Serving::start(&site, &[]);
    let before = results(&server.get("/search/?q=wooden+boats"));
    assert_eq!(before.len(), 2);
    let post = post(2, "New boats", "", "They are wooden.");
    let files: &[(&str, &[u8])] = &[
        ("content/posts/title.md", post.as_bytes()),
        ("content/posts/new.md", post.as_bytes()),
    ];
    site.commit("main", files);
    assert_status(&site.pull(&[]), 0);
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let asking = scope.spawn(|| {
            let mut asked = 0;
            while !done.load(Ordering::SeqCst) || asked == 0 {
                assert_eq!(results(&server.get("/search/?q=wooden+boats")), before);
                // What is found is there, as it was found.
                for (address, title) in &before {
                    let page = server.get(address);
                    assert!(page.status == 200 && page.text().contains(title), "{title}");
                }
                asked += 1;
            }
        });
        for _ in 0..3 {
            assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
        }
        done.store(true, Ordering::SeqCst);
        asking.join().unwrap();
    });
    drop(server);
    // The next server has the new state, of both.
    let server = Serving::start(&site, &[]);
    assert_eq!(results(&server.get("/search/?q=wooden+boats")).len(), 3);
}
