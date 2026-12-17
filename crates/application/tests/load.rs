//! Contract tests of `load` and `load_site` with the fakes (data-model.md "Load states";
//! FR-011 to FR-016).

mod support;

use std::path::{Path, PathBuf};

use application::configuration::{
    Invalid, Origin, Overrides, Position, ProblemCode, ReadError, SettingsLocation, load, load_site,
};
use application::telemetry::MetricKind;
use support::{SETTINGS, SITE, settings_file, site_file};
use testkit::fakes::{FakeConfigurationFiles, FakeMetrics};

fn location(origin: Origin) -> SettingsLocation {
    SettingsLocation {
        path: PathBuf::from(SETTINGS),
        origin,
    }
}

fn valid_files() -> FakeConfigurationFiles {
    FakeConfigurationFiles::default()
        .with_file(Path::new(SETTINGS), settings_file().root)
        .with_file(Path::new(SITE), site_file().root)
}

fn outcomes(metrics: &FakeMetrics) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    metrics
        .recorded()
        .into_iter()
        .filter(|r| r.kind == MetricKind::Histogram)
        .map(|r| (r.name, r.labels))
        .collect()
}

fn codes(invalid: &Invalid) -> Vec<(PathBuf, ProblemCode)> {
    invalid
        .files
        .iter()
        .flat_map(|(file, problems)| problems.iter().map(move |p| (file.clone(), p.code)))
        .collect()
}

#[test]
fn a_valid_configuration_loads_with_both_files_and_its_fingerprint() {
    let metrics = FakeMetrics::default();
    let loaded = load(
        &valid_files(),
        &metrics,
        &location(Origin::Option),
        &Overrides::default(),
    )
    .unwrap();
    assert_eq!(
        loaded.files,
        vec![PathBuf::from(SETTINGS), PathBuf::from(SITE)]
    );
    assert_eq!(loaded.site.title().as_str(), "Example");
    assert_eq!(loaded.fingerprint, loaded.site.fingerprint());
    assert_eq!(loaded.settings.site_directory().path(), Path::new("/site"));
    assert_eq!(
        outcomes(&metrics),
        vec![(
            "whisper.configuration.load.duration",
            vec![("outcome", "valid")]
        )]
    );
}

#[test]
fn the_site_configuration_refuses_links_and_the_settings_file_allows_them() {
    let files = valid_files().with_link(Path::new(SETTINGS));
    let metrics = FakeMetrics::default();
    let overrides = Overrides::default();
    assert!(load(&files, &metrics, &location(Origin::Option), &overrides).is_ok());

    let files = valid_files().with_link(Path::new(SITE));
    let invalid = load(&files, &metrics, &location(Origin::Option), &overrides).unwrap_err();
    assert_eq!(
        codes(&invalid),
        vec![(PathBuf::from(SITE), ProblemCode::IsLink)]
    );
    assert_eq!(
        outcomes(&metrics).last().map(|(_, labels)| labels.clone()),
        Some(vec![("outcome", "invalid")])
    );
}

#[test]
fn problems_in_the_settings_stop_before_the_site_configuration_is_read() {
    let files = FakeConfigurationFiles::default().with_read_error(
        Path::new(SETTINGS),
        ReadError::Syntax(vec![
            (Position::new(1, 3), "expected `=`".to_owned()),
            (Position::new(4, 1), "unclosed table".to_owned()),
        ]),
    );
    let invalid = load(
        &files,
        &FakeMetrics::default(),
        &location(Origin::Option),
        &Overrides::default(),
    )
    .unwrap_err();
    assert_eq!(
        codes(&invalid),
        vec![
            (PathBuf::from(SETTINGS), ProblemCode::Syntax),
            (PathBuf::from(SETTINGS), ProblemCode::Syntax),
        ]
    );
}

#[test]
fn each_read_error_maps_to_its_problem_code_with_the_path() {
    let cases = [
        (ReadError::NotFound, ProblemCode::NotFound),
        (
            ReadError::Unreadable {
                reason: "denied".to_owned(),
            },
            ProblemCode::Unreadable,
        ),
        (
            ReadError::TooLarge { limit: 1_048_576 },
            ProblemCode::TooLarge,
        ),
        (
            ReadError::NotUtf8 {
                position: Position::new(2, 5),
            },
            ProblemCode::NotUtf8,
        ),
        (ReadError::ByteOrderMark, ProblemCode::ByteOrderMark),
        (ReadError::IsLink, ProblemCode::IsLink),
        (
            ReadError::Syntax(vec![(Position::new(1, 1), "bad".to_owned())]),
            ProblemCode::Syntax,
        ),
    ];
    for (error, code) in cases {
        let files = FakeConfigurationFiles::default()
            .with_file(Path::new(SETTINGS), settings_file().root)
            .with_read_error(Path::new(SITE), error.clone());
        let invalid = load(
            &files,
            &FakeMetrics::default(),
            &location(Origin::Option),
            &Overrides::default(),
        )
        .unwrap_err();
        assert_eq!(
            codes(&invalid),
            vec![(PathBuf::from(SITE), code)],
            "{error:?}"
        );
        let problem = invalid.files[0].1.iter().next().unwrap();
        if code == ProblemCode::NotFound {
            assert!(problem.help.as_deref().unwrap().contains("whisper init"));
        }
        if code == ProblemCode::NotUtf8 {
            assert_eq!(problem.position, Some(Position::new(2, 5)));
        }
    }
}

#[test]
fn a_missing_settings_file_says_where_its_path_came_from() {
    for (origin, words) in [
        (Origin::Option, "--settings"),
        (Origin::Environment, "WHISPER_SETTINGS"),
        (Origin::Default, "default location"),
    ] {
        let invalid = load(
            &FakeConfigurationFiles::default(),
            &FakeMetrics::default(),
            &location(origin),
            &Overrides::default(),
        )
        .unwrap_err();
        let problem = invalid.files[0].1.iter().next().unwrap();
        assert_eq!(problem.code, ProblemCode::NotFound);
        assert_eq!(problem.file, PathBuf::from(SETTINGS));
        assert!(
            problem.help.as_deref().unwrap().contains(words),
            "{origin:?}"
        );
    }
}

#[test]
fn the_default_settings_file_may_be_missing_when_the_site_directory_is_given() {
    let files = FakeConfigurationFiles::default().with_file(Path::new(SITE), site_file().root);
    let overrides = Overrides {
        base: PathBuf::from("/work"),
        site_directory: Some(PathBuf::from("/site")),
        repository: None,
    };
    let loaded = load(
        &files,
        &FakeMetrics::default(),
        &location(Origin::Default),
        &overrides,
    )
    .unwrap();
    assert_eq!(loaded.files, vec![PathBuf::from(SITE)]);

    let named = load(
        &files,
        &FakeMetrics::default(),
        &location(Origin::Option),
        &overrides,
    );
    assert!(named.is_err(), "a named settings file must exist");
}

#[test]
fn an_invalid_site_configuration_gives_nothing() {
    let files = FakeConfigurationFiles::default()
        .with_file(Path::new(SETTINGS), settings_file().root)
        .with_file(Path::new(SITE), settings_file().root);
    let invalid = load(
        &files,
        &FakeMetrics::default(),
        &location(Origin::Option),
        &Overrides::default(),
    )
    .unwrap_err();
    assert!(invalid.total() >= 1);
    assert!(
        codes(&invalid)
            .iter()
            .all(|(file, _)| file == &PathBuf::from(SITE))
    );
}

#[test]
fn load_site_checks_only_the_repository() {
    let metrics = FakeMetrics::default();
    let files = FakeConfigurationFiles::default().with_file(Path::new(SITE), site_file().root);
    let (site, fingerprint) = load_site(&files, &metrics, Path::new("/site/repository")).unwrap();
    assert_eq!(fingerprint, site.fingerprint());
    assert_eq!(outcomes(&metrics).len(), 1);

    let invalid = load_site(
        &FakeConfigurationFiles::default(),
        &metrics,
        Path::new("/site/repository"),
    )
    .unwrap_err();
    assert_eq!(
        codes(&invalid),
        vec![(PathBuf::from(SITE), ProblemCode::NotFound)]
    );
    assert_eq!(
        outcomes(&metrics).last().map(|(_, labels)| labels.clone()),
        Some(vec![("outcome", "invalid")])
    );
}
