//! The span and metric `load` and `load_site` emit, in a test binary of its own: tracing caches
//! whether a call site is wanted, and tests running at the same time without a subscriber would
//! otherwise race with the capture (docs/contributing/observability.md).

#[path = "it/support/mod.rs"]
mod support;

use std::path::{Path, PathBuf};

use application::configuration::{Origin, Overrides, SettingsLocation, load, load_site};
use support::{abs, settings, settings_file, site, site_file};
use testkit::fakes::FakeConfigurationFiles;

fn location(origin: Origin) -> SettingsLocation {
    SettingsLocation {
        path: PathBuf::from(settings()),
        origin,
    }
}

fn valid_files() -> FakeConfigurationFiles {
    FakeConfigurationFiles::default()
        .with_file(Path::new(settings()), settings_file().root)
        .with_file(Path::new(site()), site_file().root)
}

#[test]
fn each_load_opens_one_span_naming_its_layer_and_outcome() {
    let (_, captured) = testkit::telemetry::capture(|metrics| {
        load(
            &valid_files(),
            metrics,
            &location(Origin::Option),
            &Overrides::default(),
        )
    });
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.configuration.load")
        .unwrap();
    assert_eq!(
        span.fields.get("layer").map(String::as_str),
        Some("instance")
    );
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("valid")
    );
    assert!(
        captured
            .events
            .iter()
            .any(|e| e.message == "reading site configuration")
    );
    // No setting value from either file appears in any span field, event message, or field.
    let emitted: Vec<&String> = captured
        .spans
        .iter()
        .flat_map(|s| s.fields.values())
        .chain(captured.events.iter().flat_map(|e| e.fields.values()))
        .chain(captured.events.iter().map(|e| &e.message))
        .collect();
    for value in [
        "Example",
        "https://example.com/",
        "Europe/London",
        "staging",
    ] {
        assert!(
            emitted.iter().all(|text| !text.contains(value)),
            "{value} in {emitted:?}"
        );
    }

    let (_, captured) = testkit::telemetry::capture(|metrics| {
        load_site(
            &FakeConfigurationFiles::default(),
            metrics,
            Path::new(abs("/site/repository")),
        )
    });
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.configuration.load")
        .unwrap();
    assert_eq!(span.fields.get("layer").map(String::as_str), Some("site"));
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("invalid")
    );
    assert_eq!(captured.metrics.len(), 1);
}
