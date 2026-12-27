//! What pictures cost a check and visitors (specs/037-media-references). The bounds are the spec's in builds without
//! debug assertions, and larger otherwise.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use adapter_config::{ContentDirectory, DocumentFrontMatter};
use adapter_markup::Markdown;
use application::content::{Formats, SiteRules, check_content};
use domain::configuration::TimeZoneName;
use testkit::fakes::FakeMetrics;

/// The posts of the site.
const POSTS: usize = 10_000;

/// The pictures in each post, of which no two are the same.
const PICTURES: usize = 5;

/// The most that the check of a site may take, in hundredths of what it takes without a file to look for.
const MOST: u32 = if cfg!(debug_assertions) { 200 } else { 110 };

/// The path of the picture `number` below `media/`.
fn picture(number: usize) -> String {
    format!("{}/{number}.jpg", number / 200)
}

/// Writes a site to `top` whose posts have pictures at addresses that begin with `start`.
fn write(top: &Path, start: &str) {
    let folder = top.join("content/posts");
    fs::create_dir_all(&folder).unwrap();
    let text = "A line of the body of a post, long enough to give it some weight.\n".repeat(12);
    for index in 0..POSTS {
        let mut post = format!(
            "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-01-01T00:00:00Z\n+++\n"
        );
        for number in index * PICTURES..(index + 1) * PICTURES {
            post.push_str(&text);
            let _ = write!(post, "\n![Boat {number}]({start}{})\n\n", picture(number));
        }
        fs::write(folder.join(format!("p{index}.md")), post).unwrap();
    }
}

/// How long the check of the site in `top` takes.
fn checked(top: &Path) -> Duration {
    let zone = TimeZoneName::parse("Europe/London").unwrap();
    let started = Instant::now();
    let checked = check_content(
        &ContentDirectory,
        Formats {
            front_matter: &DocumentFrontMatter,
            markup: &Markdown,
        },
        &FakeMetrics::default(),
        top,
        SiteRules {
            zone: &zone,
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    );
    let elapsed = started.elapsed();
    assert_eq!(checked.invalid, None);
    assert_eq!(checked.set.len(), POSTS);
    elapsed
}

/// SC-003: looking for 50,000 files adds at most a tenth to the check of 10,000 posts.
#[test]
fn looking_for_fifty_thousand_media_adds_little_to_a_check() {
    let (local, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(local.path(), "../../media/");
    write(elsewhere.path(), "https://example.com/");
    for number in 0..POSTS * PICTURES {
        let file = local.path().join("media").join(picture(number));
        if number.is_multiple_of(200) {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        fs::write(file, "").unwrap();
    }
    // The shortest of several is that which was disturbed the least.
    let shortest = |all: &[Duration]| all.iter().min().copied().unwrap_or_default();
    let rounds = (0..5).map(|_| (checked(local.path()), checked(elsewhere.path())));
    let (with, without): (Vec<_>, Vec<_>) = rounds.unzip();
    let (with, without) = (shortest(&with), shortest(&without));
    println!("{with:?} with files to look for, and {without:?} without");
    assert!(with * 100 < without * MOST, "{with:?} and {without:?}");
}

/// How many pictures each post of SC-004 has.
#[cfg(unix)]
const SHOWN: usize = 20;

/// SC-004: with pictures of a service that nobody can reach, and in more widths, pages are answered as quickly as
/// others. The bound is the spec's in builds without debug assertions and ten times it otherwise. Unix only, as the
/// site is that of `serve_timing`.
#[cfg(unix)]
#[test]
fn fifty_visitors_get_pages_with_media_of_a_service_that_is_away() {
    use crate::library::{grant, install, name};
    use crate::serve_timing::{MEASURING, SLACK, fifty_visitors, over, site_of};
    use crate::serving::Serving;
    use crate::site_repository::{ONE, site_toml};
    use testkit::http::Connection;

    let _measuring = MEASURING.lock();
    let text = "A line of the body of a post, long enough to give it some weight.\n".repeat(8);
    let body = |index: usize| {
        let pictures = (0..SHOWN).map(|number| {
            format!("{text}\n![Boat {number}](library:photos/{index}/boat-{number}.jpg)\n\n")
        });
        pictures.collect::<String>()
    };
    let site = site_of(&site_toml(ONE), 10_000, 10, body);
    // The posts were imported past the working copy, whose files the next commit has.
    site.git
        .run(&site.origin, &["reset", "--hard", "--quiet"])
        .unwrap();
    install(&site, "acme/photocloud", "photocloud.example");
    grant(
        &site,
        &[("acme/photocloud", &["regatta.photocloud.example"])],
    );
    name(&site, &[("photos", "acme/photocloud", "regatta")], "");
    let started = Instant::now();
    let server = Serving::start(&site, &[]);
    println!("started with a new index in {:?}", started.elapsed());
    let page = server.get("/2026/01/01/p1/").text();
    let shown = "<img src=\"https://regatta.photocloud.example/1/boat-";
    assert_eq!(page.matches(shown).count(), SHOWN, "{page}");
    assert_eq!(page.matches("/w640/1/boat-").count(), SHOWN, "{page}");
    let slow = fifty_visitors(|visitor| over(Connection::open(server.address).unwrap(), visitor));
    println!("95 % within {slow:?}");
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}
