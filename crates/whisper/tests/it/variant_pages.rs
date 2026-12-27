//! Pictures in several widths, on every sort of page (specs/037-media-references US5).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use domain::extension::Need;
use testkit::conformance::picture_reader::png;

use crate::accessibility::elements;
use crate::components::{add, commit_texts};
use crate::default_theme::add_to;
use crate::library::{grant, naming, provider};
use crate::searching::post;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site};

const CLOUD: &str = "acme/photocloud";

const HOST: &str = "regatta.photocloud.example";

/// The widths of the provider here.
const WIDTHS: [u32; 5] = [320, 640, 1280, 1920, 2560];

const FIELDS: &str = "featured_image: { file: large.png, alt: The harbour }\n\
    gallery:\n  - { file: large.png, alt: The boats }\n  - { file: small.png, alt: A buoy }\n\
    \x20 - { file: \"library:photos/finish.jpg\", alt: The finish, width: 1600, height: 900 }\n";

const BODY: &str = "![The pier](../../media/large.png)\n\n\
    <img src=\"../../media/large.png\" alt=\"Narrow\" width=\"100\">\n\n![A gull](library:photos/gull.jpg)\n";

/// The page of the item with them.
pub const ITEM: &str = "/2025/12/02/harbour/";

/// A site with a picture of 4,000 pixels in every place, in the widths of a provider that is granted `hosts`; with
/// the default theme if it is `themed`.
pub fn site(hosts: &[&str], themed: bool) -> Site {
    let site = Site::new(ONE);
    let plugin = provider(CLOUD, "1.0.0", "photocloud.example", Need::Optional);
    let widths = format!("widths = {WIDTHS:?}");
    add(
        &site,
        CLOUD,
        plugin.manifest_with("widths = [320, 640]", &widths),
    );
    grant(&site, &[(CLOUD, hosts)]);
    let mut toml = naming(
        &[("photos", CLOUD, "regatta")],
        "\n[media]\nvariants = \"photos\"\n",
    );
    if themed {
        toml = toml.replacen("[site]\n", "[site]\ntheme = \"whispercms/default\"\n", 1);
    }
    commit_texts(
        &site,
        &[
            ("site.toml".to_owned(), toml),
            (
                "content/posts/harbour.md".to_owned(),
                post(2, "Harbour", FIELDS, BODY),
            ),
        ],
    );
    let (large, small) = (png(4000, 3000), png(300, 200));
    site.commit(
        "main",
        &[("media/large.png", &large), ("media/small.png", &small)],
    );
    if themed {
        add_to(&site);
    }
    site
}

/// The address of the local picture `name` in the width `width`, which has all of the site's own address in it.
pub fn local(name: &str, width: u32) -> String {
    format!("https://{HOST}/of/w{width}/http%3A%2F%2Flocalhost%3A8080%2Fmedia%2F{name}")
}

/// The text, the widths, and `sizes` of each picture of `page`.
fn pictures(page: &str) -> Vec<(String, Option<String>, bool)> {
    let all = elements(page).into_iter().filter(|one| one.name == "img");
    let of = all.map(|one| {
        let widths = one.get("srcset").map(ToOwned::to_owned);
        let alt = one.get("alt").unwrap().to_owned();
        (alt, widths, one.get("sizes").is_some())
    });
    of.collect()
}

/// `srcset` with the address that `at` gives for each of `widths`, and then `last`.
fn offered(widths: &[u32], at: impl Fn(u32) -> String, last: Option<&str>) -> String {
    let all = widths
        .iter()
        .map(|width| format!("{} {width}w", at(*width)));
    let all: Vec<_> = all.chain(last.map(ToOwned::to_owned)).collect();
    all.join(", ")
}

/// The independent test on the built-in pages and in the default theme (scenarios 1 and 2): in bodies without
/// `sizes`, and elsewhere with them; never wider than the picture.
#[test]
fn every_picture_is_offered_in_the_widths_that_it_can_have() {
    let large = offered(
        &WIDTHS,
        |width| local("large.png", width),
        Some("/media/large.png 4000w"),
    );
    let at = |name: &'static str| move |width| format!("https://{HOST}/w{width}/{name}");
    let finish = offered(
        &[320, 640, 1280],
        at("finish.jpg"),
        Some(&format!("https://{HOST}/finish.jpg 1600w")),
    );
    let gull = offered(&WIDTHS, at("gull.jpg"), None);
    let shown = |alt: &str, widths: &str, sizes| {
        let widths = (!widths.is_empty()).then(|| widths.to_owned());
        (alt.to_owned(), widths, sizes)
    };
    let expected = [
        shown("The harbour", &large, true),
        shown("The pier", &large, false),
        shown("Narrow", "", false),
        shown("A gull", &gull, false),
        shown("The boats", &large, true),
        shown("A buoy", "", false),
        shown("The finish", &finish, true),
    ];
    for themed in [false, true] {
        let server = Serving::start(&site(&[HOST], themed), &[]);
        let page = server.get(ITEM).text();
        assert_eq!(pictures(&page), expected, "{page}");
        // Each has its size, so that the page does not jump (scenario 3).
        let sized = " width=\"4000\" height=\"3000\"";
        assert_eq!(page.matches(sized).count(), 3, "{page}");
        assert!(page.contains(" width=\"1600\" height=\"900\""), "{page}");
        // A feed has whole addresses, also of the picture itself.
        let feed = server.get("/feed/").text();
        let whole = "http://localhost:8080/media/large.png 4000w&quot;";
        assert!(feed.contains(whole), "{feed}");
        assert!(
            feed.contains(&(local("large.png", 320) + " 320w, ")),
            "{feed}"
        );
    }
}

/// Without the grant, or with one for another host, there are the pictures of the site themselves.
#[test]
fn a_service_that_is_not_granted_makes_no_widths() {
    let server = Serving::start(&site(&["other.example"], false), &[]);
    let page = server.get(ITEM).text();
    let none = |alt: &str| (alt.to_owned(), None, false);
    let left = ["The harbour", "The pier", "Narrow", "The boats", "A buoy"];
    assert_eq!(pictures(&page), left.map(none), "{page}");
    assert!(!page.contains(HOST), "{page}");
}
