//! Contract tests of `load`, `load_settings`, and `load_site` with the fakes (data-model.md "Load states";
//! FR-011 to FR-016).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::{Path, PathBuf};

use application::configuration::Value;
use application::configuration::{
    Invalid, Origin, Overrides, Position, ProblemCode, ReadError, SettingsLocation, load,
    load_settings, load_site, load_site_at,
};
use application::repository::{GitError, SiteRepositories};
use application::telemetry::MetricKind;
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::{CommitId, EntryKind};
use support::{abs, entry, file, settings, settings_file, site, site_file};
use testkit::fakes::{
    FakeConfigurationFiles, FakeCredentials, FakeMetrics, FakeRepositories, FakeRepository,
};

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
        vec![PathBuf::from(settings()), PathBuf::from(site())]
    );
    assert_eq!(loaded.site.title().as_str(), "Example");
    assert_eq!(loaded.fingerprint, loaded.site.fingerprint());
    assert_eq!(
        loaded.settings.site_directory().path(),
        Path::new(abs("/site"))
    );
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
    let files = valid_files().with_link(Path::new(settings()));
    let metrics = FakeMetrics::default();
    let overrides = Overrides::default();
    assert!(load(&files, &metrics, &location(Origin::Option), &overrides).is_ok());

    let files = valid_files().with_link(Path::new(site()));
    let invalid = load(&files, &metrics, &location(Origin::Option), &overrides).unwrap_err();
    assert_eq!(
        codes(&invalid),
        vec![(PathBuf::from(site()), ProblemCode::IsLink)]
    );
    assert_eq!(
        outcomes(&metrics).last().map(|(_, labels)| labels.clone()),
        Some(vec![("outcome", "invalid")])
    );
}

#[test]
fn problems_in_the_settings_stop_before_the_site_configuration_is_read() {
    let files = FakeConfigurationFiles::default().with_read_error(
        Path::new(settings()),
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
            (PathBuf::from(settings()), ProblemCode::Syntax),
            (PathBuf::from(settings()), ProblemCode::Syntax),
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
            .with_file(Path::new(settings()), settings_file().root)
            .with_read_error(Path::new(site()), error.clone());
        let invalid = load(
            &files,
            &FakeMetrics::default(),
            &location(Origin::Option),
            &Overrides::default(),
        )
        .unwrap_err();
        assert_eq!(
            codes(&invalid),
            vec![(PathBuf::from(site()), code)],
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
        assert_eq!(problem.file, PathBuf::from(settings()));
        assert!(
            problem.help.as_deref().unwrap().contains(words),
            "{origin:?}"
        );
    }
}

#[test]
fn the_default_settings_file_may_be_missing_when_the_site_directory_is_given() {
    let files = FakeConfigurationFiles::default().with_file(Path::new(site()), site_file().root);
    let overrides = Overrides {
        base: PathBuf::from(abs("/work")),
        site_directory: Some(PathBuf::from(abs("/site"))),
        repository: None,
        ..Overrides::default()
    };
    let loaded = load(
        &files,
        &FakeMetrics::default(),
        &location(Origin::Default),
        &overrides,
    )
    .unwrap();
    assert_eq!(loaded.files, vec![PathBuf::from(site())]);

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
        .with_file(Path::new(settings()), settings_file().root)
        .with_file(Path::new(site()), settings_file().root);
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
            .all(|(file, _)| file == &PathBuf::from(site()))
    );
}

#[test]
fn load_site_checks_only_the_repository() {
    let metrics = FakeMetrics::default();
    let files = FakeConfigurationFiles::default().with_file(Path::new(site()), site_file().root);
    let (loaded, fingerprint) =
        load_site(&files, &metrics, Path::new(abs("/site/repository"))).unwrap();
    assert_eq!(fingerprint, loaded.fingerprint());
    assert_eq!(outcomes(&metrics).len(), 1);

    let invalid = load_site(
        &FakeConfigurationFiles::default(),
        &metrics,
        Path::new(abs("/site/repository")),
    )
    .unwrap_err();
    assert_eq!(
        codes(&invalid),
        vec![(PathBuf::from(site()), ProblemCode::NotFound)]
    );
    assert_eq!(
        outcomes(&metrics).last().map(|(_, labels)| labels.clone()),
        Some(vec![("outcome", "invalid")])
    );
}

#[test]
fn load_settings_needs_no_site_configuration() {
    let metrics = FakeMetrics::default();
    let files =
        FakeConfigurationFiles::default().with_file(Path::new(settings()), settings_file().root);
    let loaded = load_settings(
        &files,
        &metrics,
        &location(Origin::Option),
        &Overrides::default(),
    )
    .unwrap();
    assert_eq!(loaded.site_directory().path(), Path::new(abs("/site")));
    assert_eq!(
        outcomes(&metrics),
        vec![(
            "whisper.configuration.load.duration",
            vec![("outcome", "valid")]
        )]
    );
}

#[test]
fn load_settings_reports_what_load_reports_for_the_settings() {
    let metrics = FakeMetrics::default();
    let files = FakeConfigurationFiles::default().with_read_error(
        Path::new(settings()),
        ReadError::Syntax(vec![(Position::new(1, 3), "expected `=`".to_owned())]),
    );
    let overrides = Overrides::default();
    let invalid =
        load_settings(&files, &metrics, &location(Origin::Option), &overrides).unwrap_err();
    let from_load = load(&files, &metrics, &location(Origin::Option), &overrides).unwrap_err();
    assert_eq!(codes(&invalid), codes(&from_load));
    assert_eq!(
        codes(&invalid),
        vec![(PathBuf::from(settings()), ProblemCode::Syntax)]
    );
    assert_eq!(
        outcomes(&metrics).first().map(|(_, labels)| labels.clone()),
        Some(vec![("outcome", "invalid")])
    );
    let missing = load_settings(
        &FakeConfigurationFiles::default(),
        &metrics,
        &location(Origin::Default),
        &Overrides {
            base: PathBuf::from(abs("/work")),
            site_directory: Some(PathBuf::from(abs("/site"))),
            repository: None,
            ..Overrides::default()
        },
    )
    .unwrap();
    assert_eq!(missing.site_directory().path(), Path::new(abs("/site")));
}

/// A repository whose commit has `files`, and the commit.
fn committed(files: &[(&str, EntryKind, &[u8])]) -> (FakeRepositories, FakeRepository, CommitId) {
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/remote"));
    let main = BranchName::new("main").unwrap();
    let commit = repositories.remote(&source).commit_kinds(&main, files);
    let credentials = FakeCredentials::default();
    let clone = repositories.clone_from(&source, Path::new("/c"), &commit, &credentials);
    (repositories, clone.unwrap(), commit)
}

#[test]
fn the_configuration_of_a_commit_loads_whatever_the_working_copy_holds() {
    let files = FakeConfigurationFiles::default().with_document("site", site_file().root);
    let (_, clone, commit) = committed(&[("site.toml", EntryKind::File, b"site")]);
    clone.edit("site.toml", Some(b"changed"));
    let metrics = FakeMetrics::default();
    let (loaded, fingerprint) = load_site_at(&clone, &files, &metrics, &commit)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.title().as_str(), "Example");
    assert_eq!(fingerprint, loaded.fingerprint());
    assert_eq!(outcomes(&metrics)[0].1, vec![("outcome", "valid")]);
}

#[test]
fn the_problems_of_a_commit_s_configuration_are_those_of_the_file() {
    let invalid = file("site.toml", vec![entry(3, "schema", Value::Integer(1))]);
    let files = FakeConfigurationFiles::default().with_document("empty", invalid.root);
    for (tree, code) in [
        (
            ("other.toml", EntryKind::File, &b""[..]),
            ProblemCode::NotFound,
        ),
        (("site.toml", EntryKind::Link, b"x"), ProblemCode::IsLink),
        (
            ("site.toml/x", EntryKind::File, b""),
            ProblemCode::Unreadable,
        ),
        (
            ("site.toml", EntryKind::File, b"empty"),
            ProblemCode::MissingSetting,
        ),
    ] {
        let (_, clone, commit) = committed(&[tree]);
        let metrics = FakeMetrics::default();
        let invalid = load_site_at(&clone, &files, &metrics, &commit)
            .unwrap()
            .unwrap_err();
        let first = codes(&invalid).first().cloned();
        assert_eq!(first, Some((PathBuf::from("site.toml"), code)), "{tree:?}");
        assert_eq!(outcomes(&metrics)[0].1, vec![("outcome", "invalid")]);
    }
}

#[test]
fn a_repository_that_cannot_be_read_is_not_a_problem_of_the_configuration() {
    let (repositories, clone, commit) = committed(&[("site.toml", EntryKind::File, b"site")]);
    repositories.fail("read", GitError::NoRepository { path: "/c".into() });
    let files = FakeConfigurationFiles::default();
    let metrics = FakeMetrics::default();
    assert!(load_site_at(&clone, &files, &metrics, &commit).is_err());
}
