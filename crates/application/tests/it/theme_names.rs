//! What an author is told of the templates that an address could be shown with
//! (specs/032-default-theme FR-020, contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::path::Path;
use std::sync::atomic::Ordering;

use application::extensions::{Addressed, TrialSite, page_names, parse_manifest};
use application::serving::AnswerError;
use domain::extension::Manifest;
use testkit::fakes::{FakeConfigurationFiles, FakeMetrics};
use testkit::packages::Package;

use crate::served::{SOURCES, Served};
use crate::themed::{PLAIN, now, post, site, theme_module};

const OFFER: &str = "\n[templates]\nhierarchy = true\n\n[templates.offers.landing]\n\
                     name = \"Landing\"\nkinds = [\"post\"]\n";

/// A theme with a feed and an address of its own, that offers `landing` for posts.
fn offering() -> Manifest {
    let routes = ["GET fallback", "GET feed:atom", "GET /topics/{name}/"];
    let package = Package::theme(PLAIN, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.9\"")
        .routing(&routes, &theme_module())
        .stating(OFFER);
    let documents = FakeConfigurationFiles::default().with_flat_documents();
    let text = package.text("extension.toml");
    parse_manifest(&documents, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

fn example() -> Served {
    let first = post("A", 2, "template = \"landing\"", "Hi\n");
    site(&[
        ("content/posts/a.md", first.as_str()),
        ("content/posts/b.md", &post("B", 3, "", "Ho\n")),
    ])
}

fn told(
    served: &Served,
    theme: Option<&Manifest>,
    address: &str,
) -> Result<Addressed, AnswerError> {
    let media = ["media/logo.png".to_owned()].into();
    let site = TrialSite {
        engine: &served.themes.engine,
        index: &served.index,
        site: &served.site,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        rendered: &served.rendered,
        markup: &served.markup,
        built_in: &SOURCES,
        media: &media,
        icon: None,
        kept_out: false,
    };
    page_names(&site, theme, &FakeMetrics::default(), (address, now()))
}

/// The names at `address`, and whether something is there.
fn named(theme: Option<&Manifest>, address: &str) -> (Vec<String>, bool) {
    match told(&example(), theme, address).unwrap() {
        Addressed::Page { names, found } => {
            (names.iter().map(ToString::to_string).collect(), found)
        }
        other => panic!("{address}: {other:?}"),
    }
}

#[test]
fn a_page_has_its_names_the_most_specific_one_first() {
    let theme = offering();
    let of_a = [
        "landing",
        "single-post-a",
        "single-post",
        "single",
        "singular",
        "index",
    ];
    let cases: [(&str, &[&str], bool); 7] = [
        ("/2026/01/02/a/", &of_a, true),
        ("/2026/01/02/a/?x=1", &of_a, true),
        (
            "/2026/01/03/b/",
            &[
                "single-post-b",
                "single-post",
                "single",
                "singular",
                "index",
            ],
            true,
        ),
        ("/", &["front-page", "home", "index"], true),
        ("/search/?q=hi", &["search", "index"], true),
        // The search has no such page.
        ("/search/page/9/?q=hi", &["404", "index"], false),
        ("/nothing/", &["404", "index"], false),
    ];
    for (address, names, found) in cases {
        let expected: Vec<String> = names.iter().map(ToString::to_string).collect();
        assert_eq!(named(Some(&theme), address), (expected, found), "{address}");
    }
    // No address at all.
    assert!(!named(Some(&theme), "nothing").1);
}

#[test]
fn a_template_that_the_theme_does_not_offer_is_no_name() {
    let mut theme = offering();
    theme.templates.offers = domain::theme::Offers::default();
    let (names, _) = named(Some(&theme), "/2026/01/02/a/");
    assert_eq!(names[0], "single-post-a");
    // Without a theme it is unknown whether one offers it.
    assert_eq!(named(None, "/2026/01/02/a/").0[0], "landing");
}

#[test]
fn what_is_no_page_of_the_site_says_so() {
    let (served, theme) = (example(), offering());
    let own = |address: &str| match told(&served, Some(&theme), address).unwrap() {
        Addressed::Named(target) => target.map(|target| target.to_string()),
        other => panic!("{address}: {other:?}"),
    };
    assert_eq!(own("/topics/sea/").as_deref(), Some("/topics/{name}/"));
    assert_eq!(own("/feed/"), None);
    let base = "https://example.com";
    for (address, to) in [
        ("/2026/01/02/a", "/2026/01/02/a/"),
        ("/topics/sea", "/topics/sea/"),
    ] {
        assert_eq!(
            told(&served, Some(&theme), address).unwrap(),
            Addressed::Elsewhere(format!("{base}{to}"))
        );
    }
    assert_eq!(
        told(&served, None, "/media/logo.png").unwrap(),
        Addressed::File
    );
    for address in ["/robots.txt", "/sitemap.xml"] {
        assert_eq!(told(&served, None, address).unwrap(), Addressed::File);
    }
}

#[test]
fn an_index_that_cannot_be_read_is_an_error_at_every_read() {
    for address in ["/2026/01/02/a/", "/search/?q=hi", "/nothing/"] {
        let served = example();
        let mut failed = 0;
        for left in 0.. {
            served.index.left.store(left, Ordering::Relaxed);
            match told(&served, None, address) {
                Ok(addressed) => {
                    assert!(matches!(addressed, Addressed::Page { .. }), "{address}");
                    break;
                }
                Err(error) => assert!(matches!(error, AnswerError::Index(_)), "{address}"),
            }
            failed += 1;
        }
        assert!(failed > 0, "{address}");
    }
}
