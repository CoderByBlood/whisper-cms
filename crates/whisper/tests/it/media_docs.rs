//! docs/guide/media.md says what is true: its texts are shown with its settings, its template shows them in a theme,
//! and its plugin builds and passes its test (specs/037-media-references FR-033).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;

use domain::extension::{Capability, Need};
use testkit::packages::Package;
use testkit::packages::modules::answering;

use crate::components::{add, commit_texts};
use crate::extensions::Shop;
use crate::process::text;
use crate::searching::settings;
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site, assert_status};
use crate::starter::{build, repository};
use crate::theme_docs::{blocks, codes, column_of};
use crate::themes::{everything, theme};

const DOCS: &str = include_str!("../../../../docs/guide/media.md");

/// The block `name` of the guide.
fn block(name: &str) -> String {
    let mut all = blocks(DOCS, "media").into_iter();
    all.find(|(one, _)| *one == name).unwrap().1
}

/// The declaration of the guide, as `[media]` of a manifest.
fn declaration() -> String {
    block("provider").replace("package.metadata.whispercms.", "")
}

/// The site of the guide, with `theme` if that is not empty: its two texts, its libraries, and the plugin with its grant.
fn site(theme: &str) -> Site {
    let site = Site::new(ONE);
    let theme = match theme {
        "" => String::new(),
        id => format!("theme = \"{id}\"\n"),
    };
    let plugin = Package::plugin("acme/photocloud", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .requesting(Capability::ServeMedia, Need::Required);
    add(&site, "acme/photocloud", plugin.stating(&declaration()));
    let library = block("library");
    let both = library.clone() + "\n" + &library.replace("library.photos", "library.sounds");
    let front = "+++\ntitle = \"Soup\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-01T00:00:00Z\n+++\n";
    let grants = format!("schema = 1\nkind = \"grants\"\n\n{}", block("grant"));
    let mut files = vec![
        (
            "site.toml".to_owned(),
            settings("en", &format!("\n{both}\n{}", block("variants")))
                .replace("[site]\n", &format!("[site]\n{theme}")),
        ),
        ("policy/grants.toml".to_owned(), grants),
        (
            "content/posts/2026/soup.md".to_owned(),
            front.to_owned() + &block("body"),
        ),
        ("content/pages/regatta.md".to_owned(), block("item")),
    ];
    let media = ["soup.jpg", "buoy.jpg", "results.pdf"];
    files.extend(media.map(|name| (format!("media/2026/{name}"), "x".repeat(2048))));
    commit_texts(&site, &files);
    site
}

#[test]
fn the_texts_of_the_guide_are_shown_with_its_settings() {
    let site = site("");
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["validate"], &[], None), 0);
    let listed = site.whisper(&["library", "list"], &[], None);
    let line = "photos  acme/photocloud, from regatta.photocloud.example; used in 2 items\n";
    assert!(text(&listed.stdout).starts_with(line), "{listed:?}");

    let server = Serving::start(&site, &[]);
    let start = "https://regatta.photocloud.example/2026/start.jpg";
    let soup = server.get("/2026/12/01/soup/").text();
    for part in [
        "src=\"/media/2026/soup.jpg\" alt=\"A bowl of soup\"",
        &format!("src=\"{start}\" alt=\"The start of the race\""),
        "https://regatta.photocloud.example/w480/2026/start.jpg 480w",
        "https://regatta.photocloud.example/fetch/w480/http%3A%2F%2F",
    ] {
        assert!(soup.contains(part), "{part}: {soup}");
    }
    let regatta = server.get("/regatta/").text();
    for part in [
        &format!("src=\"{start}\" alt=\"Twelve boats at the start\""),
        "alt=\"A boat rounds the first buoy\"",
        "The first round",
        "alt=\"Two boats at the finish\"",
        "<a href=\"/media/2026/results.pdf\">All results</a>",
        "<a href=\"https://regatta.photocloud.example/2026/interview.mp3\">The winners, in their own words</a>",
    ] {
        assert!(regatta.contains(part), "{part}: {regatta}");
    }
}

#[test]
fn the_template_of_the_guide_shows_the_media_of_an_item() {
    let site = site("acme/plain");
    let module = answering(&[], &[&everything("page")]);
    let shown = block("template").replace("item.", "found.item.");
    let package = theme(&["GET fallback"], &module).with("templates/page.html", shown.as_bytes());
    add(&site, "acme/plain", package);
    let page = Serving::start(&site, &[]).get("/regatta/").text();
    for part in [
        "sizes=\"(min-width: 42rem) 20rem, 100vw\" loading=\"lazy\"> The first round</li>",
        "alt=\"Two boats at the finish\"",
        "<li><a href=\"/media/2026/results.pdf\">All results</a> (2 KB)</li>",
        "/2026/interview.mp3\">The winners, in their own words</a></li>",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
}

/// A theme has each value that the guide lists.
#[test]
fn a_medium_has_what_the_guide_says() {
    let found = include_str!("../../../sdk/src/theme/found.rs");
    let (_, body) = found.split_once("\npub struct Medium {\n").unwrap();
    let (body, _) = body.split_once("\n}").unwrap();
    let fields: BTreeSet<_> = body
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
        .map(|(field, _)| if field == "media_type" { "type" } else { field })
        .collect();
    let told: BTreeSet<_> = column_of(DOCS, "\n## Media in a theme\n", 0)
        .into_iter()
        .flat_map(codes)
        .collect();
    assert_eq!(told, fields);
}

#[test]
fn the_plugin_of_the_guide_builds_and_passes_its_test() {
    let shop = Shop::new();
    let new = block("new");
    let new: Vec<_> = new.trim_end().split(' ').skip(2).collect();
    let sdk = repository();
    shop.run(&[&new[..], &["--sdk", &sdk]].concat(), 0);
    let folder = shop.work().join("photocloud");
    let path = folder.join("Cargo.toml");
    let project = fs::read_to_string(&path).unwrap();
    let (before, rest) = project
        .split_once("[package.metadata.whispercms.media]")
        .unwrap();
    let (_, after) = rest.split_once("\n# A project of its own").unwrap();
    let project = format!(
        "{before}{}\n# A project of its own{after}",
        block("provider")
    );
    fs::write(&path, project).unwrap();
    fs::write(folder.join("tests/media.toml"), block("test")).unwrap();
    build(&shop, &folder);
    let tested = shop.tested(&[&arg(&folder)], 0);
    assert!(tested.ends_with("1 test, 0 failed\n"), "{tested}");
}
