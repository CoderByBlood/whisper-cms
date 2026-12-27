//! The span, events, and metric of `check_content` (research R12), in a test binary of its own:
//! tracing caches whether a call site is wanted, and tests running at the same time without a
//! subscriber would otherwise race with the capture (docs/contributing/observability.md).

#[path = "it/support/mod.rs"]
mod support;

use std::path::Path;

use application::content::{ContentFile, FrontMatterFormat, check_content, write_content_file};
use domain::configuration::TimeZoneName;
use support::{abs, policy_set};
use testkit::content::sample_items;
use testkit::fakes::{FakeContentFiles, FakeFrontMatter};
use tracing::Level;

const SECRETS: [&str; 5] = ["Hello", "quoted", "ana", "2026/hello", "Body text"];

#[test]
fn checking_opens_one_span_and_counts_items_by_kind_and_outcome() {
    let repository = Path::new(abs("/site/repository"));
    let fm = FakeFrontMatter::default();
    let mut files = FakeContentFiles::default();
    for item in sample_items() {
        let file = ContentFile {
            format: FrontMatterFormat::Toml,
            item: item.clone(),
            body: "Body text\n".to_owned(),
        };
        let path = format!("content/{}/{}.md", item.kind().folder(), item.path());
        files = files.with_file(&repository.join(path), write_content_file(&fm, &file));
    }
    files = files
        .with_file(
            &repository.join("content/posts/broken.md"),
            "no front matter",
        )
        .with_file(
            &repository.join("content/pages/broken.md"),
            "no front matter",
        );
    let policy = policy_set().unwrap();
    let (checked, captured) = testkit::telemetry::capture(|metrics| {
        check_content(
            &files,
            application::content::Formats {
                front_matter: &fm,
                markup: &testkit::fakes::FakeMarkup,
            },
            metrics,
            repository,
            application::content::SiteRules {
                zone: &TimeZoneName::parse("UTC").unwrap(),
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
            Some(&policy),
        )
    });
    assert!(checked.invalid.is_some());
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.content.check")
        .unwrap();
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("invalid")
    );
    let counts: Vec<(f64, Vec<(&str, &str)>)> = captured
        .metrics
        .iter()
        .map(|m| {
            assert_eq!(m.name, "whisper.content.items");
            (m.value, m.labels.clone())
        })
        .collect();
    assert_eq!(
        counts,
        [
            (2.0, vec![("kind", "post"), ("outcome", "valid")]),
            (1.0, vec![("kind", "post"), ("outcome", "invalid")]),
            (2.0, vec![("kind", "page"), ("outcome", "invalid")]),
        ]
    );
    // The page's parent is not in the site, so the page has a conflict and counts as invalid
    // with the file that has no front matter.
    for event in captured.events.iter().filter(|e| e.level <= Level::INFO) {
        let text = format!("{} {:?}", event.message, event.fields);
        assert!(SECRETS.iter().all(|s| !text.contains(s)), "{text}");
    }
    for span in &captured.spans {
        let text = format!("{:?}", span.fields);
        assert!(SECRETS.iter().all(|s| !text.contains(s)), "{text}");
    }
    for metric in &captured.metrics {
        let text = format!("{:?}", metric.labels);
        assert!(SECRETS.iter().all(|s| !text.contains(s)), "{text}");
    }
}

#[test]
fn a_valid_site_records_a_valid_outcome_and_an_empty_one_no_counts() {
    let repository = Path::new(abs("/site/repository"));
    let (_, captured) = testkit::telemetry::capture(|metrics| {
        check_content(
            &FakeContentFiles::default(),
            application::content::Formats {
                front_matter: &FakeFrontMatter::default(),
                markup: &testkit::fakes::FakeMarkup,
            },
            metrics,
            repository,
            application::content::SiteRules {
                zone: &TimeZoneName::parse("UTC").unwrap(),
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
        )
    });
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.content.check")
        .unwrap();
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("valid")
    );
    assert_eq!(captured.metrics.len(), 0);
}
