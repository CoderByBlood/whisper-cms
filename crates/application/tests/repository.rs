//! The repository use cases against the fakes: opening, cloning, and pulling, and the remote's
//! credentials (FR-001 to FR-007, FR-016a, FR-016b, FR-017).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

mod support;

use std::path::{Path, PathBuf};

use application::repository::{
    GitError, RemoteCredentials, SecretCredentials, SiteRepositories, SiteRepository,
    check_integrity, open_or_clone, pull,
};
use application::secrets::{NewSecret, SecretsError, SiteEnvironments, set_secret};
use domain::configuration::{
    EnvironmentName, InstanceSettings, RemoteAddress, RepositorySource, SiteDirectory,
};
use domain::repository::{
    CheckedOut, IntegrityProblem, ObjectKind, UpdateStatus, WorkingCopyUpdate,
};
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use support::abs;
use testkit::conformance::repository::Names;
use testkit::fakes::{
    FakeCredentials, FakeKeySource, FakeMetrics, FakeRepositories, FakeSecretsStore,
};

fn source() -> RepositorySource {
    RepositorySource::Local(PathBuf::from(abs("/source")))
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn settings(repository: Option<RepositorySource>) -> InstanceSettings {
    InstanceSettings::new(
        SiteDirectory::new(PathBuf::from(abs("/site"))).unwrap(),
        repository,
    )
}

fn clone_path() -> PathBuf {
    settings(None).site_directory().repository()
}

#[test]
fn an_existing_repository_is_opened_without_contacting_the_source() {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let _ = fakes.remote(&source()).commit(&names.main, &[("a", b"a")]);
    fakes
        .clone_from(&source(), &clone_path(), &FakeCredentials::default())
        .unwrap();
    let credentials = FakeCredentials::default();
    let (_, cloned) = open_or_clone(
        &fakes,
        &settings(Some(source())),
        &credentials,
        &FakeMetrics::default(),
    )
    .unwrap();
    assert!(!cloned);
    assert_eq!(fakes.calls(), ["clone", "open"]);
    assert_eq!(credentials.asked(), 0);
}

#[test]
fn a_missing_repository_is_cloned_from_the_source() {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let commit = fakes.remote(&source()).commit(&names.main, &[("a", b"a")]);
    let (repository, cloned) = open_or_clone(
        &fakes,
        &settings(Some(source())),
        &FakeCredentials::default(),
        &FakeMetrics::default(),
    )
    .unwrap();
    assert!(cloned);
    assert_eq!(repository.head(&names.main), Ok(Some(commit)));
    assert_eq!(fakes.calls(), ["open", "clone", "head"]);
}

#[test]
fn nothing_to_clone_from_is_reported() {
    let fakes = FakeRepositories::default();
    let result = open_or_clone(
        &fakes,
        &settings(None),
        &FakeCredentials::default(),
        &FakeMetrics::default(),
    );
    assert_eq!(result.err(), Some(GitError::NoSource));
    let ssh = RepositorySource::Remote(RemoteAddress::parse("ssh://git.example/site.git").unwrap());
    let result = open_or_clone(
        &fakes,
        &settings(Some(ssh)),
        &FakeCredentials::default(),
        &FakeMetrics::default(),
    );
    assert_eq!(
        result.err(),
        Some(GitError::UnsupportedRemote {
            address: "ssh://git.example/site.git".to_owned()
        })
    );
    fakes.fail(
        "open",
        GitError::Damaged {
            reason: "broken".to_owned(),
        },
    );
    assert!(matches!(
        open_or_clone(
            &fakes,
            &settings(Some(source())),
            &FakeCredentials::default(),
            &FakeMetrics::default()
        ),
        Err(GitError::Damaged { .. })
    ));
    assert_eq!(fakes.calls(), ["open", "open", "open"]);
}

/// A clone of a source whose `main` has one commit, with the fakes and the names.
fn cloned() -> (FakeRepositories, Names, impl SiteRepository) {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let _ = fakes
        .remote(&source())
        .commit(&names.main, &[("site.toml", b"title = 1\n")]);
    let repository = fakes
        .clone_from(&source(), &clone_path(), &FakeCredentials::default())
        .unwrap();
    (fakes, names, repository)
}

#[test]
fn a_pull_moves_fast_forwards_and_new_branches_in_one_transaction() {
    let (fakes, names, repository) = cloned();
    let before = repository.head(&names.main).unwrap().unwrap();
    let remote = fakes.remote(&source());
    let main = remote.commit(&names.main, &[("a.md", b"a")]);
    let staging = remote.commit(&names.staging, &[("s.md", b"s")]);
    let credentials = FakeCredentials::with_token("unused");
    let outcome = pull(
        &repository,
        Some(&source()),
        &names.environments,
        &credentials,
        &FakeMetrics::default(),
    )
    .unwrap();
    let statuses: Vec<_> = outcome.updates.iter().map(|u| u.status.clone()).collect();
    assert_eq!(
        statuses,
        [
            UpdateStatus::FastForward {
                from: before.clone(),
                to: main.clone()
            },
            UpdateStatus::Created(staging.clone()),
        ]
    );
    assert_eq!(
        outcome.working_copy,
        WorkingCopyUpdate::Updated {
            from: Some(before),
            to: main.clone()
        }
    );
    assert!(outcome.is_clean());
    assert_eq!(repository.head(&names.main), Ok(Some(main)));
    assert_eq!(repository.head(&names.staging), Ok(Some(staging)));
    assert_eq!(
        fakes
            .calls()
            .iter()
            .filter(|call| **call == "move_branches")
            .count(),
        1
    );
    assert_eq!(credentials.asked(), 0);
    let again = pull(
        &repository,
        Some(&source()),
        &names.environments,
        &credentials,
        &FakeMetrics::default(),
    )
    .unwrap();
    assert!(
        again
            .updates
            .iter()
            .all(|u| matches!(u.status, UpdateStatus::Current(_)))
    );
    assert_eq!(again.working_copy, WorkingCopyUpdate::Unchanged);
}

#[test]
fn a_rewritten_branch_is_refused_while_the_others_move() {
    let (fakes, names, repository) = cloned();
    let local = repository.head(&names.main).unwrap().unwrap();
    let remote = fakes.remote(&source());
    let rewritten = remote.rewrite(&names.main);
    let staging = remote.commit(&names.staging, &[("s.md", b"s")]);
    let outcome = pull(
        &repository,
        Some(&source()),
        &names.environments,
        &FakeCredentials::default(),
        &FakeMetrics::default(),
    )
    .unwrap();
    assert_eq!(
        outcome
            .refused()
            .map(|u| u.status.clone())
            .collect::<Vec<_>>(),
        [UpdateStatus::Refused {
            local: local.clone(),
            remote: rewritten
        }]
    );
    assert!(!outcome.is_clean());
    assert_eq!(repository.head(&names.main), Ok(Some(local)));
    assert_eq!(repository.head(&names.staging), Ok(Some(staging)));
    assert_eq!(outcome.working_copy, WorkingCopyUpdate::Unchanged);
}

#[test]
fn an_interrupted_update_is_finished_by_the_next_pull() {
    let (fakes, names, repository) = cloned();
    let main = fakes
        .remote(&source())
        .commit(&names.main, &[("a.md", b"a")]);
    fakes.repository(&clone_path()).interrupt_next_update();
    let pulled = || {
        pull(
            &repository,
            Some(&source()),
            &names.environments,
            &FakeCredentials::default(),
            &FakeMetrics::default(),
        )
    };
    assert!(matches!(pulled(), Err(GitError::Io { .. })));
    assert_eq!(
        pulled().unwrap().working_copy,
        WorkingCopyUpdate::Finished { to: main }
    );
}

#[test]
fn changed_files_stop_the_working_copy_update() {
    let (fakes, names, repository) = cloned();
    let _ = fakes
        .remote(&source())
        .commit(&names.main, &[("a.md", b"a")]);
    fakes
        .repository(&clone_path())
        .edit("site.toml", Some(b"edited"));
    let result = pull(
        &repository,
        Some(&source()),
        &names.environments,
        &FakeCredentials::default(),
        &FakeMetrics::default(),
    );
    assert_eq!(
        result.err(),
        Some(GitError::WorkingCopyChanged {
            paths: vec!["site.toml".to_owned()]
        })
    );
}

#[test]
fn a_pull_needs_a_supported_source() {
    let (fakes, names, repository) = cloned();
    let calls = fakes.calls().len();
    let pulled = |source: Option<&RepositorySource>| {
        pull(
            &repository,
            source,
            &names.environments,
            &FakeCredentials::default(),
            &FakeMetrics::default(),
        )
        .err()
    };
    assert_eq!(pulled(None), Some(GitError::NoSource));
    let ssh = RepositorySource::Remote(RemoteAddress::parse("git@git.example:site.git").unwrap());
    assert!(matches!(
        pulled(Some(&ssh)),
        Some(GitError::UnsupportedRemote { .. })
    ));
    assert_eq!(fakes.calls().len(), calls);
}

#[test]
fn a_failing_step_stops_the_pull_with_its_error() {
    let (fakes, names, repository) = cloned();
    let _ = fakes.remote(&source()).rewrite(&names.main);
    let broken = GitError::Damaged {
        reason: "broken".to_owned(),
    };
    for operation in [
        "fetch",
        "head",
        "contains",
        "move_branches",
        "update_working_copy",
    ] {
        fakes.fail(operation, broken.clone());
        let result = pull(
            &repository,
            Some(&source()),
            &names.environments,
            &FakeCredentials::default(),
            &FakeMetrics::default(),
        );
        assert_eq!(result.err(), Some(broken.clone()), "{operation}");
    }
}

#[test]
fn credentials_are_asked_for_only_when_the_remote_demands_them() {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let https =
        RepositorySource::Remote(RemoteAddress::parse("https://git.example/site.git").unwrap());
    let remote = fakes.remote(&https);
    let _ = remote.commit(&names.main, &[("a", b"a")]);
    remote.require_token("right");
    let credentials = FakeCredentials::with_token("right");
    let (repository, _) = open_or_clone(
        &fakes,
        &settings(Some(https.clone())),
        &credentials,
        &FakeMetrics::default(),
    )
    .unwrap();
    assert_eq!(credentials.asked(), 1);
    let refused = pull(
        &repository,
        Some(&https),
        &names.environments,
        &FakeCredentials::with_token("wrong"),
        &FakeMetrics::default(),
    );
    assert!(matches!(
        refused,
        Err(GitError::CredentialsRefused {
            token_stored: true,
            ..
        })
    ));
}

const TOKEN: &str = "ghp-token-value-0123";

fn store_token(store: &FakeSecretsStore, keys: &FakeKeySource, environment: &str) {
    let environments = [EnvironmentName::new(environment).unwrap()];
    let new = NewSecret {
        environment,
        name: SecretName::git_remote_token(),
        value: SecretValue::new(TOKEN.as_bytes().to_vec()).unwrap(),
        now: Timestamp::UNIX_EPOCH,
    };
    set_secret(
        store,
        keys,
        &FakeMetrics::default(),
        SiteEnvironments::Defined(&environments),
        new,
    )
    .unwrap();
}

#[test]
fn secret_credentials_read_the_environments_token() {
    let store = FakeSecretsStore::default();
    let keys = FakeKeySource::platform();
    let metrics = FakeMetrics::default();
    let production = || Ok(EnvironmentName::new("production").unwrap());
    let staging = Ok(EnvironmentName::new("staging").unwrap());
    let read = |environment| {
        SecretCredentials::new(&store, &keys, &metrics, environment)
            .token()
            .map(|token| token.map(|token| token.expose().to_vec()))
    };
    assert_eq!(read(production()), Ok(None));
    store_token(&store, &keys, "production");
    assert_eq!(read(production()), Ok(Some(TOKEN.as_bytes().to_vec())));
    assert_eq!(read(staging), Ok(None));
    assert_eq!(
        read(Err(GitError::EnvironmentRequired {
            defined: Vec::new()
        })),
        Err(GitError::EnvironmentRequired {
            defined: Vec::new()
        })
    );
    keys.set_unavailable(true);
    assert!(matches!(
        read(production()),
        Err(GitError::Credentials(SecretsError::KeyUnavailable { .. }))
    ));
}

#[test]
fn a_clone_path_is_inside_the_site_directory() {
    assert_eq!(clone_path(), Path::new(abs("/site")).join("repository"));
}

#[test]
fn the_integrity_report_is_the_repository_s_for_the_site_s_environments() {
    let (fakes, names, repository) = cloned();
    let main = repository.head(&names.main).unwrap().unwrap();
    let metrics = FakeMetrics::default();
    let sound = check_integrity(&repository, &names.environments, &metrics).unwrap();
    assert_eq!(
        sound.checked_out,
        Some(CheckedOut {
            branch: names.main.clone(),
            commit: main.clone()
        })
    );
    let heads: Vec<_> = sound
        .heads
        .iter()
        .map(|head| (head.environment.as_str(), head.commit.clone()))
        .collect();
    assert_eq!(
        heads,
        [("production", Some(main.clone())), ("staging", None)]
    );
    assert_eq!(
        sound.problems,
        [IntegrityProblem::MissingBranch {
            environment: EnvironmentName::new("staging").unwrap(),
            branch: names.staging.clone(),
        }]
    );
    let local = fakes.repository(&clone_path());
    local.lose(&main);
    local.edit("site.toml", Some(b"edited"));
    let damaged = check_integrity(&repository, &names.environments, &metrics).unwrap();
    assert!(damaged.problems.contains(&IntegrityProblem::MissingObject {
        environment: EnvironmentName::new("production").unwrap(),
        object: main.object().clone(),
        kind: ObjectKind::Commit,
    }));
    assert!(damaged.problems.contains(&IntegrityProblem::ChangedFile {
        path: "site.toml".to_owned()
    }));
    fakes.fail(
        "verify",
        GitError::Io {
            path: clone_path(),
            reason: "unreadable".to_owned(),
        },
    );
    assert!(matches!(
        check_integrity(&repository, &names.environments, &metrics),
        Err(GitError::Io { .. })
    ));
}
