//! The span and metrics of `rebuild_index` (research R12; FR-014), in a test binary of its own:
//! tracing caches whether a call site is wanted, and tests running at the same time without a
//! subscriber would otherwise race with the capture (docs/observability.md).

use std::path::{Path, PathBuf};

use application::content::{ContentFile, FrontMatterFormat, write_content_file};
use application::index::rebuild_index;
use application::repository::{SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, RepositorySource, TimeZoneName};
use domain::content::ContentKind;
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
    let terms = testkit::content::sample_term_files(&front_matter);
    let files: Vec<(&str, &[u8])> = written
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .chain(
            terms
                .iter()
                .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
        )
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
        rebuild_index(
            clone,
            front_matter,
            store,
            metrics,
            &zone,
            &testkit::content::sample_taxonomies(),
            None,
        )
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
    let samples = sample_indexed_items();
    let count = |kind| {
        let found = samples
            .iter()
            .filter(|item| item.item.kind() == kind)
            .count();
        f64::from(u32::try_from(found).unwrap())
    };
    assert_eq!(
        items,
        [
            (count(ContentKind::Post), vec![("kind", "post")]),
            (count(ContentKind::Page), vec![("kind", "page")])
        ]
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

#[test]
fn a_listing_runs_in_its_span_with_counts_and_no_content() {
    let commit = domain::repository::CommitId::from_bytes([0xab; 20]);
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let build = application::index::IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION,
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
    };
    let store = FakeIndexStore::default().with_index(build, &sample_indexed_items());
    let moment = jiff::Timestamp::from_second(1_797_000_000).unwrap();
    let (listed, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_content(&store, &commit, &zone, moment)
    });
    let listed = listed.unwrap();
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.content.list")
        .unwrap();
    let field = |name: &str| span.fields.get(name).map(String::as_str);
    assert_eq!(field("commit"), Some(commit.as_str()));
    assert_eq!(field("moment"), Some(moment.to_string().as_str()));
    assert_eq!(
        field("posts"),
        Some(listed.posts.len().to_string().as_str())
    );
    assert_eq!(
        field("pages"),
        Some(listed.pages.len().to_string().as_str())
    );
    let texts = format!("{:?}{:?}", captured.spans, captured.events);
    for secret in ["hello", "Hello", "équipe", "Heading", "2026/", "about"] {
        assert!(!texts.contains(secret), "{secret} in {texts}");
    }
    // A refused listing counts nothing.
    let other = domain::repository::CommitId::from_bytes([0xcd; 20]);
    let (refused, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_content(&store, &other, &zone, moment)
    });
    assert!(refused.is_err());
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.content.list")
        .unwrap();
    assert_eq!(span.fields.get("posts"), None);
}

#[test]
fn a_term_listing_runs_in_its_span_with_counts_and_no_names() {
    let commit = domain::repository::CommitId::from_bytes([0xab; 20]);
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let taxonomies = testkit::content::sample_taxonomies();
    let build = application::index::IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION,
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: taxonomies.clone(),
    };
    let store = FakeIndexStore::default().with_terms_index(
        build,
        &sample_indexed_items(),
        &testkit::content::sample_indexed_terms(),
    );
    let moment = jiff::Timestamp::from_second(1_797_000_000).unwrap();
    let (listed, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_terms(&store, &commit, &zone, &taxonomies, moment)
    });
    let listed = listed.unwrap();
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.taxonomy.list")
        .unwrap();
    let field = |name: &str| span.fields.get(name).map(String::as_str);
    assert_eq!(field("commit"), Some(commit.as_str()));
    assert_eq!(field("moment"), Some(moment.to_string().as_str()));
    assert_eq!(field("taxonomies"), Some("4"));
    let terms: usize = listed.taxonomies.iter().map(|t| t.terms.len()).sum();
    assert_eq!(field("terms"), Some(terms.to_string().as_str()));
    let texts = format!("{:?}{:?}", captured.spans, captured.events);
    for secret in ["guides", "Guides", "release", "beginners", "series", "Rust"] {
        assert!(!texts.contains(secret), "{secret} in {texts}");
    }
    // A refused listing counts nothing.
    let (refused, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_terms(
            &store,
            &commit,
            &zone,
            &domain::content::Taxonomies::default(),
            moment,
        )
    });
    assert!(refused.is_err());
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.taxonomy.list")
        .unwrap();
    assert_eq!(span.fields.get("terms"), None);
}
