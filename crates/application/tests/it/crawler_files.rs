//! What a server answers crawlers, and which answer wins at an address
//! (specs/038-sitemaps-discovery contracts/http.md, research R15).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::atomic::Ordering;

use application::discovery::{ServedDiscovery, StoredFile, write};
use application::index::{IndexError, IndexStore as _};
use application::serving::{Answer, AnswerError, Answers as _, TextFile};
use application::visibility::Visitors;
use domain::address::{RequestPath, Resolution};
use domain::configuration::{EnvironmentName, Fingerprint, KeptOut};
use domain::discovery::DiscoveryFile;
use jiff::{SignedDuration, Timestamp};
use testkit::fakes::{FakeFilters, FakeIndexStore};

use crate::history::{History, SITE, published, settings};
use crate::served::{Served, ask, serve, sitemap_key};
use crate::themed::{now, post};

/// The site of `text`, with one post and one page, and its index.
fn site(text: &str) -> (Served, FakeIndexStore) {
    let hello = post("Hello", 2, "", "Hi\n");
    let files = [
        ("site.toml", text),
        ("content/posts/hello.md", hello.as_str()),
        ("content/pages/about.md", &published("", "About\n")),
    ];
    let (store, _) = History::of(&[&files]).index(text);
    (serve(&store, settings(text)), store)
}

/// Writes the sitemap of `served` as it is at `at`.
fn written(served: &Served, store: &FakeIndexStore, at: Timestamp) {
    let index = store.open().unwrap();
    write(
        (&index, &served.site),
        &FakeFilters::default(),
        store,
        sitemap_key(),
        at,
        &crate::support::wanted(u32::MAX),
    )
    .unwrap();
}

/// What `served` answers at `path`, in words.
fn at(served: &Served, path: &str) -> String {
    match ask(served, path, now()).unwrap() {
        Answer::Text(TextFile::Robots(robots)) => format!("robots {}", robots.text),
        Answer::Text(TextFile::Sitemap { file, stored }) => {
            let text = served.open_sitemap(&file, &stored).unwrap().unwrap();
            let text = std::io::read_to_string(text).unwrap();
            assert_eq!(stored.length, text.len() as u64);
            let former = StoredFile {
                tag: Fingerprint::of(b"a former text"),
                ..stored
            };
            assert!(served.open_sitemap(&file, &former).unwrap().is_none());
            format!("sitemap {}", text.len())
        }
        Answer::Unwritten { retry } => format!("in {} s", retry.as_secs()),
        Answer::Redirect {
            location,
            permanent,
        } => format!("{location} {permanent}"),
        Answer::BuiltIn(page) => page.status.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn a_crawler_waits_for_the_sitemap_and_not_for_robots() {
    let (served, store) = site(SITE);
    for file in ["/sitemap.xml", "/sitemap-items-posts-1.xml?x=1"] {
        assert_eq!(at(&served, file), "in 10 s", "{file}");
    }
    let robots = at(&served, "/robots.txt?a=b");
    assert!(
        robots.ends_with("Sitemap: https://example.com/sitemap.xml\n"),
        "{robots}"
    );
    written(&served, &store, now());
    let files = store.sitemap_files();
    let whole = files.get("sitemap.xml").unwrap();
    let expected = format!("sitemap {}", whole.len());
    assert_eq!(at(&served, "/sitemap.xml"), expected);
    assert_eq!(at(&served, "/sitemap.xml?a=b"), expected);
    // A number that it does not have, and what is not written as a file's address.
    for nothing in [
        "/sitemap-items-posts-1.xml",
        "/sitemap.xml/",
        "/robots.txt/",
    ] {
        assert_eq!(at(&served, nothing), "404", "{nothing}");
    }
}

#[test]
fn a_sitemap_of_another_site_or_of_later_is_not_given() {
    let (served, store) = site(SITE);
    let index = store.open().unwrap();
    let other = domain::configuration::Fingerprint::of(b"another site");
    write(
        (&index, &served.site),
        &FakeFilters::default(),
        &store,
        other,
        now(),
        &crate::support::wanted(u32::MAX),
    )
    .unwrap();
    assert_eq!(at(&served, "/sitemap.xml"), "in 10 s");
    // The clock went back behind the last change that the sitemap shows.
    written(&served, &store, now());
    let before = now() - SignedDuration::from_hours(24 * 365 * 20);
    let early = ask(&served, "/sitemap.xml", before).unwrap();
    assert!(matches!(early, Answer::Unwritten { .. }), "{early:?}");
}

#[test]
fn the_addresses_of_wordpress_lead_to_the_sitemap_unless_the_owner_says_otherwise() {
    let (served, _) = site(SITE);
    for former in ["/wp-sitemap.xml", "/wp-sitemap-posts-post-1.xml?x=1"] {
        assert_eq!(at(&served, former), "/sitemap.xml true", "{former}");
    }
    let own = format!("{SITE}[[redirects]]\nfrom = \"/wp-sitemap.xml\"\nto = \"/about/\"\n");
    let (served, _) = site(&own);
    assert_eq!(at(&served, "/wp-sitemap.xml"), "/about/ true");
    let other = "/wp-sitemap-posts-post-1.xml";
    assert_eq!(at(&served, other), "/sitemap.xml true");
}

#[test]
fn a_redirect_may_lead_to_a_file() {
    let redirects = "[[redirects]]\nfrom = \"/map/\"\nto = \"/sitemap.xml\"\n";
    let (served, _) = site(&format!("{SITE}{redirects}"));
    assert_eq!(at(&served, "/map/"), "/sitemap.xml true");
}

#[test]
fn below_a_path_there_is_a_sitemap_and_no_robots() {
    let text = SITE.replace("https://example.com/", "https://example.com/blog/");
    let (served, store) = site(&text);
    assert_eq!(at(&served, "/blog/robots.txt"), "404");
    assert_eq!(at(&served, "/robots.txt"), "NotFound");
    assert_eq!(
        at(&served, "/blog/wp-sitemap.xml"),
        "/blog/sitemap.xml true"
    );
    written(&served, &store, now());
    assert!(at(&served, "/blog/sitemap.xml").starts_with("sitemap "));
}

#[test]
fn a_site_may_have_no_sitemap() {
    let (served, store) = site(&format!("{SITE}[sitemap]\nenabled = false\n"));
    written(&served, &store, now());
    for file in ["/sitemap.xml", "/wp-sitemap.xml"] {
        assert_eq!(at(&served, file), "404", "{file}");
    }
    assert!(!at(&served, "/robots.txt").contains("Sitemap"));
}

#[test]
fn where_search_engines_are_kept_out_there_is_no_sitemap() {
    let (mut served, store) = site(SITE);
    written(&served, &store, now());
    let environment = EnvironmentName::new("staging").unwrap();
    served.discovery =
        ServedDiscovery::new(store, sitemap_key(), (&served.site, &[]), &environment);
    assert_eq!(served.discovery.kept_out(), Some(KeptOut::Environment));
    for file in ["/sitemap.xml", "/sitemap-site-1.xml", "/wp-sitemap.xml"] {
        assert_eq!(at(&served, file), "404", "{file}");
    }
    let robots = at(&served, "/robots.txt");
    assert_eq!(robots, "robots User-agent: *\nDisallow: /_whisper/\n");
}

#[test]
fn the_files_need_nothing_of_the_content() {
    let (mut served, store) = site(SITE);
    // Every read of the index fails.
    served.index.left.store(0, Ordering::Relaxed);
    assert!(at(&served, "/robots.txt").starts_with("robots "));
    assert_eq!(at(&served, "/sitemap.xml"), "in 10 s");
    let error = ask(&served, "/wp-sitemap.xml", now()).unwrap_err();
    assert!(matches!(error, AnswerError::Index(_)), "{error}");

    // Without an index there is no sitemap yet, and one that is damaged is an error.
    let environment = EnvironmentName::new("production").unwrap();
    let empty = FakeIndexStore::default();
    served.discovery =
        ServedDiscovery::new(empty, sitemap_key(), (&served.site, &[]), &environment);
    assert_eq!(at(&served, "/sitemap.xml"), "in 10 s");
    let damaged = store.damaged_sitemap();
    served.discovery =
        ServedDiscovery::new(damaged, sitemap_key(), (&served.site, &[]), &environment);
    let error = ask(&served, "/sitemap.xml", now()).unwrap_err();
    assert!(
        matches!(error, AnswerError::Index(IndexError::Damaged { .. })),
        "{error}"
    );
}

#[test]
fn an_address_of_a_file_is_found_as_one() {
    let (served, store) = site(SITE);
    let index = store.open().unwrap();
    let resolve = |path: &str| {
        let request = RequestPath::parse(path, served.site.base_address()).unwrap();
        Visitors::new(&index, now())
            .with_files(served.site.discovery_files())
            .resolve(&request)
            .unwrap()
    };
    assert_eq!(
        resolve("/robots.txt"),
        Resolution::File(DiscoveryFile::Robots)
    );
    let former = Resolution::File(DiscoveryFile::FormerSitemap);
    assert_eq!(resolve("/wp-sitemap.xml"), former);
    // No site has an icon yet.
    assert_eq!(resolve("/favicon.ico"), Resolution::NotFound);
}
