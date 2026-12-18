//! The span and metrics of `rebuild_index` (research R12; FR-014), in a test binary of its own:
//! tracing caches whether a call site is wanted, and tests running at the same time without a
//! subscriber would otherwise race with the capture (docs/observability.md).

use std::path::{Path, PathBuf};

use application::content::{ContentFile, FrontMatterFormat, write_content_file};
use application::index::rebuild_index;
use application::repository::{SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, RepositorySource, TimeZoneName};
use domain::repository::VerifiedRecord;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};
use testkit::fakes::{FakeCredentials, FakeFrontMatter, FakeIndexStore, FakeRepository};
use testkit::telemetry::Captured;

/// Text that must never appear in a span, an event, or a label: paths, titles, slugs, bodies,
/// and the commit.
const SECRETS: [&str; 6] = ["hello", "Hello", "équipe", "Heading", "2026/", "c0c0c0"];

/// A clone of a site holding the sample items, its `main` verified unless `verified` is false,
/// and the front matter that wrote them.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn site(verified: bool) -> (FakeRepository, FakeFrontMatter) {
    let front_matter = FakeFrontMatter::default();
    let written: Vec<(String, String)> = sample_indexed_items()
        .into_iter()
        .map(|indexed| {
            let id = indexed.item.id();
            let file = ContentFile {
                format: FrontMatterFormat::Toml,
                item: indexed.item,
                body: indexed.body,
            };
            (
                format!("content/{}/{}.md", id.kind().folder(), id.path().as_str()),
                write_content_file(&front_matter, &file),
            )
        })
        .collect();
    let files: Vec<(&str, &[u8])> = written
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let repositories = testkit::fakes::FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let main = BranchName::new("main").unwrap();
    let commit = repositories.remote(&source).commit(&main, &files);
    let clone = repositories
        .clone_from(
            &source,
            Path::new("/sites/site"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    if verified {
        clone
            .record_verified(&VerifiedRecord::default().with(main, commit))
            .unwrap();
    }
    (clone, front_matter)
}

/// Rebuilds `clone` into `store`, capturing its telemetry.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn rebuilt(
    clone: &FakeRepository,
    front_matter: &FakeFrontMatter,
    store: &FakeIndexStore,
) -> (bool, Captured) {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let (result, captured) = testkit::telemetry::capture(|metrics| {
        rebuild_index(clone, front_matter, store, metrics, &zone, None)
    });
    (result.is_ok(), captured)
}

fn outcome(captured: &Captured) -> Option<&str> {
    captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.index.rebuild")
        .and_then(|span| span.fields.get("outcome"))
        .map(String::as_str)
}

/// Whether no span, event, or label of `captured` holds content or the commit.
fn discreet(captured: &Captured) -> bool {
    let texts = captured
        .spans
        .iter()
        .map(|span| format!("{:?}", span.fields))
        .chain(
            captured
                .events
                .iter()
                .map(|event| format!("{} {:?}", event.message, event.fields)),
        )
        .chain(
            captured
                .metrics
                .iter()
                .map(|metric| format!("{:?}", metric.labels)),
        )
        .collect::<Vec<_>>();
    texts
        .iter()
        .all(|text| SECRETS.iter().all(|secret| !text.contains(secret)))
}

#[test]
fn a_build_records_its_items_by_kind_and_its_duration() {
    let (clone, front_matter) = site(true);
    let (built, captured) = rebuilt(&clone, &front_matter, &FakeIndexStore::default());
    assert!(built);
    assert_eq!(outcome(&captured), Some("built"));
    let items: Vec<(f64, Vec<(&str, &str)>)> = captured
        .metrics
        .iter()
        .filter(|metric| metric.name == "whisper.index.items")
        .map(|metric| (metric.value, metric.labels.clone()))
        .collect();
    assert_eq!(
        items,
        [(6.0, vec![("kind", "post")]), (5.0, vec![("kind", "page")])]
    );
    let durations: Vec<&Vec<(&str, &str)>> = captured
        .metrics
        .iter()
        .filter(|metric| metric.name == "whisper.index.rebuild.duration")
        .map(|metric| &metric.labels)
        .collect();
    assert_eq!(durations, [&Vec::<(&str, &str)>::new()]);
    assert!(discreet(&captured));
}

#[test]
fn a_refused_rebuild_records_no_items_or_duration() {
    let (clone, front_matter) = site(false);
    let (built, captured) = rebuilt(&clone, &front_matter, &FakeIndexStore::default());
    assert!(!built);
    assert_eq!(outcome(&captured), Some("refused"));
    assert!(
        captured
            .metrics
            .iter()
            .all(|metric| !metric.name.starts_with("whisper.index."))
    );
    assert!(discreet(&captured));
}

#[test]
fn a_rebuild_that_cannot_write_is_failed() {
    let (clone, front_matter) = site(true);
    let store = FakeIndexStore::default().held_by_another_process();
    let (built, captured) = rebuilt(&clone, &front_matter, &store);
    assert!(!built);
    assert_eq!(outcome(&captured), Some("failed"));
    assert!(discreet(&captured));
}
