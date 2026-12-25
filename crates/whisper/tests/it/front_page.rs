//! Process tests of the front page and the posts page that an owner chooses (specs/032-default-theme
//! US2, contracts/http.md).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::{Path, PathBuf};

use crate::default_theme::{commit_files, shown_by_default};
use crate::process::{command, text};
use crate::proposals::page_theme;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};
use crate::theme_parity::site_of;
use crate::themes::THEME;

/// The site of the starter of themes with a front page, `welcome`, a posts page, `news`, and one post on
/// each page of a listing.
fn chosen() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("starters/theme/tests/front-page")
}

/// The addresses of contracts/http.md.
const TABLE: [&str; 8] = [
    "/",
    "/page/2/",
    "/welcome/",
    "/news/",
    "/news/page/2/",
    "/news/page/3/",
    "/feed/",
    "/news/feed/",
];

/// The status and the `Location` at each address of [`TABLE`].
fn table(server: &Serving) -> Vec<(u16, Option<String>)> {
    let replies = TABLE.map(|address| server.get(address));
    let shown = replies.into_iter().map(|reply| {
        let location = reply.header("location").map(str::to_owned);
        (reply.status, location)
    });
    shown.collect()
}

/// Has the site's `site.toml` changed by `change`, and serves its last commit.
fn changed(site: &Site, change: impl Fn(&str) -> String) -> Serving {
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    site.commit("main", &[("site.toml", change(&settings).as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    Serving::start(site, &[])
}

/// Without `[front_page]`.
fn without(settings: &str) -> String {
    let (before, table) = settings.split_once("[front_page]\n").unwrap();
    let rest = table.split_once("\n\n").map_or("", |(_, rest)| rest);
    format!("{before}{rest}")
}

#[test]
fn every_theme_and_none_have_the_same_pages_at_the_same_addresses() {
    let default = shown_by_default(&chosen());
    let older = site_of(&chosen(), THEME, &page_theme(""), "\"log\"");
    let none = Site::new(ONE);
    commit_files(&none, &chosen());
    let found = (200, None);
    let leads = |to: &str| (301, Some(to.to_owned()));
    let both = [
        found.clone(),
        leads("/news/page/2/"),
        leads("/"),
        found.clone(),
        found.clone(),
        (404, None),
        found.clone(),
        leads("/feed/"),
    ];
    for site in [&default, &older, &none] {
        assert_eq!(table(&Serving::start(site, &[])), both);
    }
    // What each shows there: the default theme and the built-in pages say the title and the text of the posts
    // page, and a theme that knows nothing of it shows a listing and a page, as it always did.
    for site in [&default, &none] {
        let server = Serving::start(site, &[]);
        let home = server.get("/").text();
        for part in ["<h1>Welcome aboard</h1>", "the <em>boats</em>"] {
            assert!(home.contains(part), "{part}: {home}");
        }
        let first = server.get("/news/").text();
        for part in [
            "<h1>News</h1>",
            "What <em>happens</em> here.",
            ">Newer news</a>",
        ] {
            assert!(first.contains(part), "{part}: {first}");
        }
        assert!(
            first.contains("<title>News – Sea &amp; Salt</title>"),
            "{first}"
        );
        let second = server.get("/news/page/2/").text();
        assert!(second.contains("<h1>News</h1>"), "{second}");
        assert!(!second.contains("What <em>happens</em>"), "{second}");
    }
    let server = Serving::start(&older, &[]);
    let home = server.get("/").text();
    assert!(home.contains("<title>page</title>"), "{home}");
    assert!(home.contains("<h1>Welcome aboard</h1>"), "{home}");
    assert!(server.get("/news/").text().contains("<title>home</title>"));
    drop(server);
    // Without a posts page, no address has the listing.
    let server = changed(&default, |settings| {
        settings.replace("posts = \"news\"\n", "")
    });
    let alone = [
        found.clone(),
        (404, None),
        leads("/"),
        found.clone(),
        (404, None),
        (404, None),
        found,
        (404, None),
    ];
    assert_eq!(table(&server), alone);
    assert!(
        server
            .get("/news/")
            .text()
            .contains("What <em>happens</em> here.")
    );
}

/// A reply without its moment: its status, its headers, and its page.
type Said = (u16, Vec<(String, String)>, String);

/// What a server says at each address of [`TABLE`].
fn said(server: &Serving) -> Vec<Said> {
    let replies = TABLE.map(|address| server.get(address));
    let shown = replies.into_iter().map(|reply| {
        let headers = reply.headers.iter().filter(|(name, _)| name != "date");
        (reply.status, headers.cloned().collect(), reply.text())
    });
    shown.collect()
}

/// FR-013 and SC-008.
#[test]
fn a_front_page_that_visitors_do_not_see_is_as_none() {
    let site = shown_by_default(&chosen());
    let page = "content/pages/welcome.md";
    let shown = fs::read_to_string(site.origin.join(page)).unwrap();
    for hidden in [
        shown.replace("published", "draft"),
        shown.replace("published", "private"),
        shown.replace(
            "status: published",
            "status: published\ndate: 2999-01-01T00:00:00Z",
        ),
    ] {
        site.commit("main", &[(page, hidden.as_bytes())]);
        assert_status(&site.pull(&[]), 0);
        let named = said(&Serving::start(&site, &[]));
        let settings = fs::read(site.origin.join("site.toml")).unwrap();
        let none = said(&changed(&site, without));
        // A hidden page left no address behind either, though it was at one before.
        for ((address, named), none) in TABLE.iter().zip(&named).zip(&none) {
            assert_eq!(named, none, "{address}: {hidden}");
        }
        assert!(named.first().unwrap().2.contains("Newer news"));
        site.commit("main", &[("site.toml", &settings)]);
    }
}

/// FR-012.
#[test]
fn a_new_site_has_a_front_page_that_says_that_there_is_nothing() {
    for theme in [true, false] {
        let site = Site::new(ONE);
        commit_files(&site, &chosen());
        for name in ["older", "newer"] {
            let path = format!("content/posts/{name}.md");
            let post = fs::read_to_string(site.origin.join(&path)).unwrap();
            let draft = post.replace("published", "draft");
            site.commit("main", &[(&path, draft.as_bytes())]);
        }
        if theme {
            crate::default_theme::add_to(&site);
        }
        let server = Serving::start(&site, &[]);
        let news = server.get("/news/");
        assert_eq!(news.status, 200);
        assert!(news.text().contains("here yet"), "{}", news.text());
        drop(server);
        let server = changed(&site, without);
        let home = server.get("/");
        assert_eq!(home.status, 200);
        assert!(home.text().contains("<h1>Sea &amp; Salt</h1>"));
        assert!(home.text().contains("here yet"), "{}", home.text());
        assert_eq!(server.get("/page/2/").status, 404);
    }
}

#[test]
fn an_owner_asks_what_is_where_and_is_told_of_mistakes() {
    let site = Site::new(ONE);
    commit_files(&site, &chosen());
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let resolved = |address: &str| {
        let output = site.whisper(&["address", "resolve", address], &[], None);
        assert_status(&output, 0);
        text(&output.stdout)
    };
    assert!(resolved("/").contains("welcome"), "{}", resolved("/"));
    let news = resolved("/news/");
    assert!(news.contains("listing"), "{news}");
    assert!(resolved("/page/2/").contains("/news/page/2/"));

    let place = site.origin.display().to_string();
    let validate = |status| {
        let output = command(&["validate", "--site", &place], &[]).output();
        let output = output.unwrap();
        assert_status(&output, status);
        text(&output.stdout) + &text(&output.stderr)
    };
    let fine = validate(0);
    assert!(!fine.contains("front_page"), "{fine}");
    let page = "content/pages/welcome.md";
    let shown = fs::read_to_string(site.origin.join(page)).unwrap();
    let hidden = shown.replace("published", "draft");
    site.commit("main", &[(page, hidden.as_bytes())]);
    let told = validate(0);
    assert!(told.contains("hidden-front-page"), "{told}");
    let settings = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let wrong = settings.replace("\"news\"", "\"newz\"");
    site.commit("main", &[("site.toml", wrong.as_bytes())]);
    let told = validate(78);
    for part in ["front_page.posts", "`news`"] {
        assert!(told.contains(part), "{part}: {told}");
    }
}
