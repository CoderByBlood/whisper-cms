//! The span and metrics of `rebuild_index` (research R12; FR-014), in a test binary of its own:
//! tracing caches whether a call site is wanted, and tests running at the same time without a
//! subscriber would otherwise race with the capture (docs/contributing/observability.md).

#[path = "it/support/history.rs"]
#[expect(dead_code, reason = "the tests of `it` use the rest of it")]
mod history;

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
fn site(verified: bool) -> (FakeRepository, FakeFrontMatter) {
    let items = sample_indexed_items()
        .into_iter()
        .map(|indexed| (indexed.item, indexed.body))
        .collect();
    site_of(verified, items)
}

/// A clone of a site of `items`, each with its body, and the sample terms; verified if
/// `verified`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn site_of(
    verified: bool,
    items: Vec<(domain::content::ContentItem, String)>,
) -> (FakeRepository, FakeFrontMatter) {
    let front_matter = FakeFrontMatter::default();
    let written: Vec<(String, String)> = items
        .into_iter()
        .map(|(item, body)| {
            let id = item.id();
            let file = ContentFile {
                format: FrontMatterFormat::Toml,
                item,
                body,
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
        .chain(testkit::content::SAMPLE_MEDIA.map(|path| (path, testkit::content::MEDIUM)))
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
fn rebuilt(
    clone: &FakeRepository,
    front_matter: &FakeFrontMatter,
    store: &FakeIndexStore,
) -> (bool, Captured) {
    rebuilt_with(
        clone,
        front_matter,
        store,
        &domain::content::ContentTypes::default(),
    )
}

/// Rebuilds `clone` into `store` with the content types `types`, capturing its telemetry.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn rebuilt_with(
    clone: &FakeRepository,
    front_matter: &FakeFrontMatter,
    store: &FakeIndexStore,
    types: &domain::content::ContentTypes,
) -> (bool, Captured) {
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let (result, captured) = testkit::telemetry::capture(|metrics| {
        rebuild_index(
            clone,
            &testkit::fakes::FakeConfigurationFiles::default(),
            application::content::Formats {
                front_matter,
                markup: &testkit::fakes::FakeMarkup,
            },
            store,
            metrics,
            application::content::SiteRules {
                zone: &zone,
                taxonomies: &testkit::content::sample_taxonomies(),
                types,
                permalinks: &domain::address::Permalinks::default(),
                redirects: testkit::content::default_redirects(),
                base: testkit::content::sample_base(),
                html: testkit::content::default_html(),
                language: None,
                components: domain::component::Components::NONE,
                library: &testkit::content::sample_library(),
                files: domain::discovery::DiscoveryFiles::default(),
                icon: None,
            },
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
    let store = FakeIndexStore::default().being_rebuilt();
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
        program: application::index::PROGRAM.to_owned(),
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    let store = FakeIndexStore::default().with_index(build, &sample_indexed_items());
    let moment = jiff::Timestamp::from_second(1_797_000_000).unwrap();
    let (listed, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_content(&store, &commit, rules(&zone), moment, None)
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
        application::visibility::list_content(&store, &other, rules(&zone), moment, None)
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
        program: application::index::PROGRAM.to_owned(),
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: taxonomies.clone(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    let store = FakeIndexStore::default().with_terms_index(
        build,
        &sample_indexed_items(),
        &testkit::content::sample_indexed_terms(),
    );
    let moment = jiff::Timestamp::from_second(1_797_000_000).unwrap();
    let (listed, captured) = testkit::telemetry::capture(|_| {
        application::visibility::list_terms(
            &store,
            &commit,
            application::content::SiteRules {
                zone: &zone,
                taxonomies: &taxonomies,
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
            moment,
        )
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
            application::content::SiteRules {
                zone: &zone,
                taxonomies: &domain::content::Taxonomies::default(),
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

/// The rules of a site of `zone` with no taxonomies or types of its own.
fn rules(zone: &TimeZoneName) -> application::content::SiteRules<'_> {
    static TAXONOMIES: std::sync::LazyLock<domain::content::Taxonomies> =
        std::sync::LazyLock::new(domain::content::Taxonomies::default);
    static TYPES: std::sync::LazyLock<domain::content::ContentTypes> =
        std::sync::LazyLock::new(domain::content::ContentTypes::default);
    application::content::SiteRules {
        zone,
        taxonomies: &TAXONOMIES,
        types: &TYPES,
        permalinks: testkit::content::default_permalinks(),
        redirects: testkit::content::default_redirects(),
        base: testkit::content::sample_base(),
        html: testkit::content::default_html(),
        language: None,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        files: domain::discovery::DiscoveryFiles::default(),
        icon: None,
    }
}

#[test]
fn a_type_listing_runs_in_its_span_with_its_outcome_and_no_names() {
    let commit = domain::repository::CommitId::from_bytes([0xcd; 20]);
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let types = testkit::content::sample_field_types();
    let build = application::index::IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: types.clone(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    let store = FakeIndexStore::default().with_index(build, &[]);
    let list = |types: &domain::content::ContentTypes| {
        testkit::telemetry::capture(|_| {
            application::visibility::list_types(
                &store,
                &commit,
                application::content::SiteRules {
                    zone: &zone,
                    taxonomies: &domain::content::Taxonomies::default(),
                    types,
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
            )
        })
    };
    let span_of = |captured: &Captured| {
        captured
            .spans
            .iter()
            .find(|span| span.name == "whisper.type.list")
            .cloned()
            .unwrap()
    };
    let (listed, captured) = list(&types);
    assert_eq!(listed.unwrap().types.len(), 4);
    let span = span_of(&captured);
    let field = |name: &str| span.fields.get(name).map(String::as_str);
    assert_eq!(field("outcome"), Some("listed"));
    assert_eq!(field("types"), Some("4"));
    let texts = format!("{:?}{:?}", captured.spans, captured.events);
    for name in ["recipes", "Recipes", "docs", "servings", "cuisine", "thai"] {
        assert!(
            !texts.contains(name),
            "a type, field, or value was recorded"
        );
    }
    // A refused listing records why, and no count.
    let (refused, captured) = list(&domain::content::ContentTypes::default());
    assert!(refused.is_err());
    let span = span_of(&captured);
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("other_configuration")
    );
    assert_eq!(span.fields.get("types"), None);
}

#[test]
fn a_build_records_how_many_custom_items_and_queryable_fields_it_holds() {
    // The field items, and the recipe their `related` names: a copy of the first recipe with its
    // own slug.
    let mut items = testkit::content::sample_field_items();
    let stew = items
        .iter()
        .find_map(|item| match item {
            domain::content::ContentItem::Post(post) if item.kind() != ContentKind::Post => {
                domain::content::Post::new(
                    item.kind(),
                    domain::content::ContentPath::new("2026/stew").unwrap(),
                    domain::content::Details {
                        slug: domain::content::Slug::new("stew").unwrap(),
                        ..post.details().clone()
                    },
                    false,
                )
                .ok()
            }
            _ => None,
        })
        .unwrap();
    items.push(domain::content::ContentItem::Post(stew));
    let custom = items
        .iter()
        .filter(|item| matches!(item.kind(), ContentKind::Custom(_)))
        .count();
    let items = items
        .into_iter()
        .map(|item| (item, String::new()))
        .collect();
    let (clone, front_matter) = site_of(true, items);
    let types = testkit::content::sample_field_types();
    let (built, captured) = rebuilt_with(&clone, &front_matter, &FakeIndexStore::default(), &types);
    assert!(built);
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.index.rebuild")
        .unwrap();
    let queryable: usize = types
        .iter()
        .map(|declared| declared.queryable().count())
        .sum();
    assert!(custom > 0 && queryable > 0);
    let field = |name: &str| span.fields.get(name).map(String::as_str);
    assert_eq!(field("custom_items"), Some(custom.to_string().as_str()));
    assert_eq!(
        field("queryable_fields"),
        Some(queryable.to_string().as_str())
    );
    // Every item here has a date and so an address, and posts and each dated type a listing.
    let addresses: u64 = field("addresses").unwrap().parse().unwrap();
    assert!(addresses > u64::try_from(custom).unwrap(), "{addresses}");
    // A refused rebuild records none of them.
    let (clone, front_matter) = site(false);
    let (built, captured) = rebuilt(&clone, &front_matter, &FakeIndexStore::default());
    assert!(!built);
    let span = captured
        .spans
        .iter()
        .find(|span| span.name == "whisper.index.rebuild")
        .unwrap();
    assert_eq!(span.fields.get("custom_items"), None);
    assert_eq!(span.fields.get("queryable_fields"), None);
    assert_eq!(span.fields.get("addresses"), None);
    assert!(discreet(&captured));
}

#[test]
fn a_resolution_records_its_outcome_and_target_and_never_the_address() {
    let commit = domain::repository::CommitId::from_bytes([0xab; 20]);
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let build = application::index::IndexBuild {
        schema_version: application::index::INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: commit.clone(),
        zone: zone.clone(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    };
    let items = testkit::resolution::addressed_items(&build, &sample_indexed_items());
    let store = FakeIndexStore::default().with_index(build, &items);
    // 2027-01-15, after the hello post's date.
    let moment = jiff::Timestamp::from_second(1_800_000_000).unwrap();
    let resolved = |store: &FakeIndexStore, request: &str| {
        let (report, captured) = testkit::telemetry::capture(|_| {
            application::visibility::resolve_address(store, &commit, rules(&zone), request, moment)
        });
        assert!(report.is_ok(), "{request}: {report:?}");
        let span = captured
            .spans
            .iter()
            .find(|span| span.name == "whisper.address.resolve")
            .unwrap()
            .clone();
        let texts = format!("{:?}{:?}", captured.spans, captured.events);
        // No part of the address reaches the telemetry.
        for part in ["hello", "Hello", "about", "2026", "example"] {
            assert!(!texts.contains(part), "`{part}` was recorded");
        }
        (
            span.fields.get("outcome").cloned(),
            span.fields.get("target").cloned(),
        )
    };
    let hello = items
        .iter()
        .find_map(|item| {
            item.address
                .as_ref()
                .filter(|address| address.to_string().contains("hello"))
        })
        .unwrap()
        .to_string();
    let named =
        |outcome: &str, target: Option<&str>| (Some(outcome.to_owned()), target.map(str::to_owned));
    assert_eq!(resolved(&store, &hello), named("found", Some("item")));
    assert_eq!(
        resolved(&store, &hello.to_uppercase()),
        named("redirect", Some("item"))
    );
    assert_eq!(resolved(&store, "/"), named("found", Some("listing")));
    assert_eq!(resolved(&store, "/2026/"), named("found", Some("date")));
    assert_eq!(
        resolved(&store, "/author/ana/"),
        named("found", Some("author"))
    );
    assert_eq!(resolved(&store, "/nothing/here/"), named("not_found", None));
    // A malformed request reads nothing: an empty store, whose every read fails, answers it.
    assert_eq!(
        resolved(&FakeIndexStore::default(), "/a//b/"),
        named("malformed", None)
    );
}

/// The fields of the span `name` of `captured`, and that nothing recorded holds an address, a
/// slug, or a commit of `history`.
fn recorded(
    captured: &Captured,
    name: &str,
    history: &history::History,
) -> Option<std::collections::BTreeMap<String, String>> {
    assert!(redirects_stay_out(captured, history), "{captured:?}");
    let span = captured.spans.iter().find(|span| span.name == name)?;
    Some(
        span.fields
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
    )
}

fn redirects_stay_out(captured: &Captured, history: &history::History) -> bool {
    let texts = format!("{:?}{:?}", captured.spans, captured.events);
    let commits = history.commits();
    [
        "first-slug",
        "second-slug",
        "2025",
        "old-address",
        "example",
    ]
    .into_iter()
    .chain(commits.iter().map(domain::repository::CommitId::as_str))
    .all(|secret| !texts.contains(secret))
}

#[test]
fn redirects_are_derived_and_answered_in_spans_without_addresses() {
    let declared = format!(
        "{}[[redirects]]\nfrom = \"/old-address/\"\nto = \"https://example.net/\"\n",
        history::SITE
    );
    let hello = "content/posts/hello.md";
    let history = history::History::of(&[
        &[
            ("site.toml", history::SITE),
            (hello, &history::post("first-slug", "Hi\n")),
        ],
        &[
            ("site.toml", &declared),
            (hello, &history::post("second-slug", "Hi\n")),
        ],
    ]);
    let field = |fields: &std::collections::BTreeMap<String, String>, name: &str| {
        fields.get(name).cloned().unwrap_or_default()
    };
    let ((store, _), captured) = testkit::telemetry::capture(|_| history.index(&declared));
    let derived = recorded(&captured, "whisper.redirects.derive", &history).unwrap();
    assert_eq!(
        ["commits", "automatic", "outcome"].map(|name| field(&derived, name)),
        ["2", "1", "derived"]
    );
    let rebuilt = recorded(&captured, "whisper.index.rebuild", &history).unwrap();
    assert_eq!(field(&rebuilt, "redirects"), "2");
    // What each kind of redirect answers.
    let settings = history::settings(&declared);
    let commit = history.commits().last().unwrap().clone();
    let moment = jiff::Timestamp::from_second(history::START).unwrap();
    for (request, outcome) in [
        ("/2025/01/02/first-slug/", "automatic"),
        ("/old-address/", "declared"),
    ] {
        let (report, captured) = testkit::telemetry::capture(|_| {
            let rules = application::content::SiteRules::of(&settings);
            application::visibility::resolve_address(&store, &commit, rules, request, moment)
        });
        assert!(report.is_ok());
        let resolved = recorded(&captured, "whisper.address.resolve", &history).unwrap();
        assert_eq!(field(&resolved, "outcome"), outcome);
    }
    // The listing counts them, or says why not.
    for (toml, outcome, count) in [
        (declared.as_str(), "listed", "2"),
        (history::SITE, "other_configuration", ""),
    ] {
        let settings = history::settings(toml);
        let (_, captured) = testkit::telemetry::capture(|_| {
            let rules = application::content::SiteRules::of(&settings);
            application::visibility::list_redirects(&store, &commit, rules, moment)
        });
        let listed = recorded(&captured, "whisper.redirect.list", &history).unwrap();
        assert_eq!(
            ["outcome", "redirects"].map(|name| field(&listed, name)),
            [outcome, count]
        );
    }
    // A history that cannot be read.
    history.repositories().fail(
        "line",
        application::repository::GitError::Damaged {
            reason: "told to fail".to_owned(),
        },
    );
    let (failed, captured) =
        testkit::telemetry::capture(|_| history.rebuild(&declared, &FakeIndexStore::default()));
    assert!(failed.is_err());
    let derived = recorded(&captured, "whisper.redirects.derive", &history).unwrap();
    assert_eq!(
        ["commits", "automatic", "outcome"].map(|name| field(&derived, name)),
        ["", "", "failed"]
    );
    // Without automatic redirects nothing is derived.
    let off = format!(
        "{}[permalinks]\nautomatic_redirects = false\n",
        history::SITE
    );
    let without = history::History::of(&[&[("site.toml", &off)]]);
    let (_, captured) = testkit::telemetry::capture(|_| without.index(&off));
    assert_eq!(
        recorded(&captured, "whisper.redirects.derive", &without),
        None
    );
}
