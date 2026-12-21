//! The spans of starting a server, in a test binary of its own for the reason that
//! `repository_telemetry.rs` gives (specs/018-server-runtime FR-024, research R14).

#[path = "it/support/signed.rs"]
#[expect(dead_code, reason = "this test uses only part of the signed site")]
mod signed;
#[path = "it/support/mod.rs"]
mod support;

use std::path::PathBuf;

use application::content::Formats;
use application::serving::{StartPorts, start};
use domain::configuration::{InstanceSettings, SiteDirectory};
use signed::{Site, clone_path, source};
use support::{abs, entry, replace, site_entries, table, text};
use testkit::fakes::{
    FakeCredentials, FakeFrontMatter, FakeIndexStore, FakeMarkup, FakeModuleReader,
    FakePolicyEngine, FakeSandbox, FakeSignatures,
};

#[test]
fn a_start_records_its_outcome_and_a_span_for_each_step() {
    let mut entries = site_entries();
    let only = table(vec![entry(7, "production", text("main"))]);
    replace(&mut entries, "environments", entry(6, "environments", only));
    let document = support::file("site.toml", entries).root;
    let mut site = Site::new();
    site.files = site
        .files
        .with_document("title = 1\n", document.clone())
        .with_file(&clone_path().join("site.toml"), document);
    let directory = SiteDirectory::new(PathBuf::from(abs("/site"))).unwrap();
    let settings = InstanceSettings::new(directory, Some(source()));
    let trusted = settings
        .clone()
        .with_trusted_commit(Some(site.trusted.clone()));
    let steps = [
        "repository",
        "integrity",
        "configuration",
        "extensions",
        "content",
    ];
    for (settings, outcome, steps) in [
        (settings, "no_trusted_commit", &steps[..1]),
        (trusted, "ready", &steps[..]),
    ] {
        let ((), captured) = testkit::telemetry::capture(|metrics| {
            let _ = start(
                &StartPorts {
                    repositories: &site.fakes,
                    verifier: &FakeSignatures,
                    files: &site.files,
                    engine: &FakePolicyEngine::default(),
                    formats: Formats {
                        front_matter: &FakeFrontMatter::default(),
                        markup: &FakeMarkup,
                    },
                    modules: &FakeModuleReader::default(),
                    sandbox: &FakeSandbox::default(),
                    store: &FakeIndexStore::default(),
                    metrics,
                    templates: &testkit::fakes::FakeTemplates::default(),
                },
                &settings,
                |_| FakeCredentials::default(),
                |_| {},
            );
        });
        let field = |name: &str, field: &str| -> Vec<String> {
            let spans = captured.spans.iter().filter(|span| span.name == name);
            spans.map(|span| span.fields[field].clone()).collect()
        };
        assert_eq!(field("whisper.server.start", "outcome"), [outcome]);
        assert_eq!(field("whisper.server.start.step", "step"), steps);
    }
}
