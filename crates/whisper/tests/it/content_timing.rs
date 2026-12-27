//! Checking content is quick (specs/009-posts-and-pages SC-003), with the adapters `whisper`
//! uses. The bound is SC-003's in builds without debug assertions and ten times it otherwise.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use adapter_config::{ContentDirectory, DocumentFrontMatter};
use application::content::check_content;
use domain::configuration::TimeZoneName;
use testkit::fakes::FakeMetrics;

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// The files of the site: half posts, half pages.
const FILES: usize = 10_000;

/// The size of each file.
const SIZE: usize = 10 * 1024;

/// Writes `front_matter` then a body that brings the file to [`SIZE`] bytes.
fn write(path: &Path, front_matter: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let line = "Some text of the body, which is never parsed as front matter.\n";
    let mut text = front_matter.to_owned();
    while text.len() + line.len() <= SIZE {
        text.push_str(line);
    }
    text.push_str(&"x".repeat(SIZE - text.len()));
    fs::write(path, text).unwrap();
}

/// A post in TOML or YAML.
fn post(index: usize) -> String {
    if index.is_multiple_of(2) {
        format!(
            "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T09:30:00Z\nexcerpt = \"About post {index}.\"\n+++\n"
        )
    } else {
        format!("---\ntitle: Post {index}\nauthor: ana\nsticky: true\n---\n")
    }
}

/// A page five levels deep at most: each group of five is a chain.
fn page(index: usize) -> (String, String) {
    let level = index % 5;
    let group = index / 5;
    let path = (0..=level)
        .map(|l| format!("p{group}-{l}"))
        .collect::<Vec<_>>()
        .join("/");
    let parent = (level > 0).then(|| {
        (0..level)
            .map(|l| format!("p{group}-{l}"))
            .collect::<Vec<_>>()
            .join("/")
    });
    let parent_line = |separator: &str| {
        parent
            .as_ref()
            .map_or_default(|p| format!("parent{separator}\"{p}\"\n"))
    };
    let text = if index.is_multiple_of(2) {
        format!(
            "+++\ntitle = \"Page {index}\"\nauthor = \"ana\"\n{}+++\n",
            parent_line(" = ")
        )
    } else {
        format!(
            "---\ntitle: Page {index}\nauthor: ana\n{}---\n",
            parent_line(": ")
        )
    };
    (path, text)
}

#[test]
fn ten_thousand_files_of_ten_kilobytes_are_checked_within_the_bound() {
    let site = tempfile::tempdir().unwrap();
    let content = site.path().join("content");
    for index in 0..FILES / 2 {
        write(
            &content.join(format!("posts/{}/{index}.md", index % 100)),
            &post(index),
        );
        let (path, text) = page(index);
        write(&content.join(format!("pages/{path}.md")), &text);
    }
    let zone = TimeZoneName::parse("Europe/London").unwrap();
    let started = Instant::now();
    let checked = check_content(
        &ContentDirectory,
        application::content::Formats {
            front_matter: &DocumentFrontMatter,
            markup: &adapter_markup::Markdown,
        },
        &FakeMetrics::default(),
        site.path(),
        application::content::SiteRules {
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
    assert_eq!(checked.set.len(), FILES);
    assert!(
        elapsed < Duration::from_secs(5) * SLACK,
        "checking {FILES} files took {elapsed:?}"
    );
}
