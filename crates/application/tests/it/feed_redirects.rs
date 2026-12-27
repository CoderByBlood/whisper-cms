//! Which feed an address names, and what leads to feeds (specs/031-feeds research R1).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::IndexStore as _;
use application::serving::Answer;
use application::visibility::Visitors;
use domain::address::{RequestPath, Resolution};
use testkit::content::sample_base;
use testkit::fakes::FakeIndexStore;

use crate::history::{History, SITE, post, published, target};
use crate::served::ask;
use crate::themed::{now, site_with};

const HELLO: &str = "content/posts/hello.md";

/// What `request` is answered with, in words.
fn at(store: &FakeIndexStore, request: &str) -> String {
    let index = store.open().unwrap();
    let request = RequestPath::parse(request, sample_base()).unwrap();
    match Visitors::new(&index, now()).resolve(&request).unwrap() {
        Resolution::Found { target: found, .. } => {
            assert_eq!(found.page.get(), 1);
            format!("found {}", target(&found.target))
        }
        Resolution::Redirect {
            to,
            target: found,
            permanent,
            reason,
        } => {
            let kind = if permanent { "permanent" } else { "temporary" };
            let to = to.written(sample_base());
            let to = to.strip_prefix("https://example.com").unwrap_or(&to);
            let found =
                found.map_or_else(|| "nothing known".to_owned(), |found| target(&found.target));
            format!("{} {kind} {to} {found}", reason.as_str())
        }
        Resolution::File(file) => file.path(),
        Resolution::NotFound => "not found".to_owned(),
    }
}

/// The index of the site with the settings `more` and `files`, and a post with a tag.
fn index(more: &str, files: &[(&str, &str)]) -> FakeIndexStore {
    let toml = format!("{SITE}{more}");
    let hello = tagged("one", "sea");
    let mut all = vec![("site.toml", toml.as_str()), (HELLO, hello.as_str())];
    all.extend_from_slice(files);
    History::of(&[&all]).index(&toml).0
}

/// The post `slug` with `tag`.
fn tagged(slug: &str, tag: &str) -> String {
    post(slug, "Hi\n").replacen("slug", &format!("tags = [\"{tag}\"]\nslug"), 1)
}

const RECIPES: &str = "[types.recipes]\nname = \"Recipes\"\n";

#[test]
fn every_page_that_lists_has_a_feed_in_both_formats() {
    let soup = post("soup", "Hot\n");
    let store = index(RECIPES, &[("content/recipes/soup.md", &soup)]);
    for (page, of) in [
        ("/", "posts"),
        ("/tag/sea/", "tags sea"),
        ("/author/ana/", "author ana"),
        ("/recipes/", "recipes"),
    ] {
        let rss = format!("{page}feed/");
        let atom = format!("{page}feed/atom/");
        assert_eq!(at(&store, &rss), format!("found feed rss {of}"));
        assert_eq!(at(&store, &atom), format!("found feed atom {of}"));
        for other in ["rss2", "rss", "rdf", "RSS2"] {
            let there = format!("canonical permanent {rss} feed rss {of}");
            assert_eq!(at(&store, &format!("{rss}{other}/")), there);
        }
        // As any address, however it is written.
        let there = format!("canonical permanent {atom} feed atom {of}");
        for other in [atom.trim_end_matches('/'), &atom.replace("feed", "Feed")] {
            assert_eq!(at(&store, other), there, "{other}");
        }
    }
}

#[test]
fn nothing_else_has_a_feed() {
    let about = published("", "Us\n");
    let store = index("", &[("content/pages/about.md", &about)]);
    for page in [
        "/about/",
        "/2025/01/02/one/",
        "/2025/",
        "/2025/01/02/",
        "/search/",
        "/page/2/",
        "/tag/sea/page/2/",
        "/tag/land/",
        "/author/ben/",
        "/nothing/",
        "/feed/",
        "/tag/sea/feed/",
    ] {
        for ending in ["feed/", "feed/atom/", "feed/rss2/"] {
            assert_eq!(at(&store, &format!("{page}{ending}")), "not found");
        }
    }
    for request in ["/feed/xml/", "/feed/page/2/", "/atom/", "/feed/atom/atom/"] {
        assert_eq!(at(&store, request), "not found", "{request}");
    }
    // Feeds that are turned off, or have another word.
    let off = index("[feeds]\nenabled = false\n", &[]);
    assert_eq!(at(&off, "/feed/"), "not found");
    let news = index("[feeds]\nbase = \"news\"\n", &[]);
    assert_eq!(at(&news, "/feed/"), "not found");
    assert_eq!(at(&news, "/tag/sea/news/atom/"), "found feed atom tags sea");
}

/// As everything that visitors see does. Content at the address of a feed is no valid site.
#[test]
fn a_feed_wins_over_a_redirect_of_everything_above_it() {
    let above = "[[redirects]]\nfrom = \"/tag/\"\nto = \"/about/\"\nbelow = true\n";
    let store = index(above, &[]);
    assert_eq!(at(&store, "/tag/sea/feed/"), "found feed rss tags sea");
    assert_eq!(at(&store, "/feed/"), "found feed rss posts");
}

#[test]
fn a_feed_follows_its_page() {
    let redirects = concat!(
        "[[redirects]]\nfrom = \"/news/\"\nto = \"/tag/sea/\"\npermanent = false\n",
        "[[redirects]]\nfrom = \"/older/\"\nto = \"/news/\"\n",
        "[[redirects]]\nfrom = \"/label/\"\nto = \"/tag/\"\nbelow = true\n",
        "[[redirects]]\nfrom = \"/away/\"\nto = \"https://example.org/\"\n",
        "[[redirects]]\nfrom = \"/nowhere/\"\nto = \"/tag/none/\"\n",
        "[[redirects]]\nfrom = \"/one/\"\nto = \"/2025/01/02/one/\"\n",
        "[[redirects]]\nfrom = \"/second/\"\nto = \"/news/feed/atom/\"\n",
    );
    let store = index(redirects, &[]);
    let sea = "/tag/sea/feed/ feed rss tags sea";
    assert_eq!(
        at(&store, "/news/feed/"),
        format!("declared temporary {sea}")
    );
    assert_eq!(
        at(&store, "/older/feed/rss2/"),
        format!("declared temporary {sea}")
    );
    assert_eq!(
        at(&store, "/label/sea/feed/"),
        format!("declared permanent {sea}")
    );
    // A redirect that leads to the feed of a page that is elsewhere.
    assert_eq!(
        at(&store, "/second/"),
        "declared temporary /tag/sea/feed/atom/ feed atom tags sea"
    );
    // Nobody knows whether another site has a feed there, and an item has none.
    for page in ["/away/", "/nowhere/", "/one/"] {
        assert_eq!(at(&store, &format!("{page}feed/")), "not found", "{page}");
    }
}

#[test]
fn a_feed_follows_an_archive_whose_address_changed() {
    let site = |base: &str| format!("{SITE}[permalinks]\ntag_base = \"{base}\"\n");
    let (before, after) = (site("tag"), site("topic"));
    let post = tagged("one", "sea");
    let commits: [&[(&str, &str)]; 2] = [
        &[("site.toml", &before), (HELLO, &post)],
        &[("site.toml", &after)],
    ];
    let store = History::of(&commits).index(&after).0;
    assert_eq!(
        at(&store, "/tag/sea/feed/atom/"),
        "automatic permanent /topic/sea/feed/atom/ feed atom tags sea"
    );
}

#[test]
fn a_feed_as_wordpress_writes_it_leads_to_the_feed_of_the_site() {
    let files = [("content/posts/a.md", crate::themed::post("A", 2, "", "x\n"))];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let base = SITE.replace("https://example.com/", "https://example.com/blog/");
    let served = |more: &str| site_with(&base, more, &files);
    let to = |served: &crate::served::Served, request: &str| {
        let answer = ask(served, request, now()).unwrap();
        match answer {
            Answer::Redirect {
                location,
                permanent: true,
            } => Some(location),
            _ => None,
        }
    };
    let site = served("");
    for (query, there) in [
        ("feed=rss2", "/blog/feed/"),
        ("feed=rss", "/blog/feed/"),
        ("feed=rdf", "/blog/feed/"),
        ("feed=atom", "/blog/feed/atom/"),
        ("a=1&feed=atom&b=%26", "/blog/feed/atom/?a=1&b=%26"),
    ] {
        let found = to(&site, &format!("/blog/?{query}"));
        assert_eq!(found.as_deref(), Some(there), "{query}");
    }
    for left_alone in ["?feed=", "?feed=json", "?food=atom", "2026/?feed=atom"] {
        assert_eq!(to(&site, &format!("/blog/{left_alone}")), None);
    }
    let off = served("[feeds]\nenabled = false\n");
    assert_eq!(to(&off, "/blog/?feed=atom"), None);
    let news = served("[feeds]\nbase = \"news\"\n");
    assert_eq!(
        to(&news, "/blog/?feed=atom").as_deref(),
        Some("/blog/news/atom/")
    );
    // A site has its feed also before its first post.
    let empty = site_with(&base, "", &[]);
    assert_eq!(
        to(&empty, "/blog/?feed=atom").as_deref(),
        Some("/blog/feed/atom/")
    );
}
