//! The repository use cases against the fakes: opening, cloning, and pulling, and the remote's
//! credentials (feature 07 FR-001 to FR-007, FR-016a, FR-016b, FR-017; feature 08 FR-015 to FR-017).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::signed;
use crate::support;

use std::path::{Path, PathBuf};

use application::repository::{
    GitError, RemoteCredentials, SecretCredentials, SiteRepository, WorkingFiles, check_integrity,
    open_or_clone, pull,
};
use application::secrets::{NewSecret, SecretsError, SiteEnvironments, set_secret};
use domain::configuration::{
    EnvironmentName, InstanceSettings, RemoteAddress, RepositorySource, SiteDirectory,
};
use domain::repository::{
    CheckedOut, CommitId, IntegrityProblem, ObjectKind, UpdateStatus, WorkingCopyUpdate,
};
use domain::secrets::{SecretName, SecretValue};
use jiff::Timestamp;
use signed::{Site, by, clone_path, source};
use support::abs;
use testkit::fakes::{FakeCredentials, FakeKeySource, FakeMetrics, FakeSecretsStore};

/// The settings of a site cloned from `repository`, trusting `trusted`.
fn settings(repository: Option<RepositorySource>, trusted: &CommitId) -> InstanceSettings {
    InstanceSettings::new(
        SiteDirectory::new(PathBuf::from(abs("/site"))).unwrap(),
        repository,
    )
    .with_trusted_commit(Some(trusted.clone()))
}

#[test]
fn an_existing_repository_is_opened_without_contacting_the_source() {
    let site = Site::new();
    let _ = site.cloned();
    let credentials = FakeCredentials::default();
    let (_, cloned) = open_or_clone(
        &site.fakes,
        &settings(Some(source()), &site.trusted),
        &credentials,
        &site.metrics,
    )
    .unwrap();
    assert!(!cloned);
    assert_eq!(site.fakes.calls(), ["clone", "open"]);
    assert_eq!(credentials.asked(), 0);
}

#[test]
fn a_missing_repository_is_cloned_from_the_source_at_the_trusted_commit() {
    let site = Site::new();
    let _ = site.main(by("ana", "site.toml", "2"));
    let (repository, cloned) = open_or_clone(
        &site.fakes,
        &settings(Some(source()), &site.trusted),
        &FakeCredentials::default(),
        &site.metrics,
    )
    .unwrap();
    assert!(cloned);
    assert_eq!(
        repository.head(&site.names.main),
        Ok(Some(site.trusted.clone()))
    );
    assert_eq!(site.fakes.calls(), ["open", "clone", "head"]);
}

#[test]
fn a_trusted_commit_is_needed_before_anything_is_opened_and_must_be_in_the_source() {
    let site = Site::new();
    let open = |trusted: Option<CommitId>| {
        open_or_clone(
            &site.fakes,
            &settings(Some(source()), &site.trusted).with_trusted_commit(trusted),
            &FakeCredentials::default(),
            &site.metrics,
        )
        .map(|_| ())
    };
    assert_eq!(open(None), Err(GitError::NoTrustedCommit));
    assert_eq!(GitError::NoTrustedCommit.kind(), "no_trusted_commit");
    let late = GitError::TooSlow {
        address: "https://git.example.com/site.git".to_owned(),
        limit: std::time::Duration::from_mins(10),
    };
    assert_eq!(late.kind(), "too_slow");
    assert_eq!(site.fakes.calls().len(), 0);
    let other = CommitId::from_bytes([4; 20]);
    assert_eq!(
        open(Some(other.clone())),
        Err(GitError::TrustedCommitMissing { commit: other })
    );
    assert_eq!(open(Some(site.trusted.clone())), Ok(()));
}

#[test]
fn nothing_to_clone_from_is_reported() {
    let site = Site::new();
    let open = |repository| {
        open_or_clone(
            &site.fakes,
            &settings(repository, &site.trusted),
            &FakeCredentials::default(),
            &site.metrics,
        )
        .map(|_| ())
    };
    assert_eq!(open(None), Err(GitError::NoSource));
    let ssh = RepositorySource::Remote(RemoteAddress::parse("ssh://git.example/site.git").unwrap());
    assert_eq!(
        open(Some(ssh)),
        Err(GitError::UnsupportedRemote {
            address: "ssh://git.example/site.git".to_owned()
        })
    );
    site.fakes.fail(
        "open",
        GitError::Damaged {
            reason: "broken".to_owned(),
        },
    );
    assert!(matches!(
        open(Some(source())),
        Err(GitError::Damaged { .. })
    ));
    assert_eq!(site.fakes.calls(), ["open", "open", "open"]);
}

#[test]
fn a_pull_moves_fast_forwards_and_new_branches_in_one_transaction() {
    let site = Site::new();
    let repository = site.cloned();
    let main = site.main(by("ana", "a.md", "a"));
    let staging = site.staging(by("ana", "s.md", "s"));
    let outcome = site.pull(&repository).unwrap();
    let statuses: Vec<_> = outcome.updates.iter().map(|u| u.status.clone()).collect();
    assert_eq!(
        statuses,
        [
            UpdateStatus::FastForward {
                from: site.trusted.clone(),
                to: main.clone()
            },
            UpdateStatus::Created(staging.clone()),
        ]
    );
    assert_eq!(
        outcome.working_copy,
        WorkingCopyUpdate::Updated {
            from: Some(site.trusted.clone()),
            to: main.clone()
        }
    );
    assert!(outcome.is_clean());
    assert_eq!(repository.head(&site.names.main), Ok(Some(main)));
    assert_eq!(repository.head(&site.names.staging), Ok(Some(staging)));
    assert_eq!(
        site.fakes
            .calls()
            .iter()
            .filter(|call| **call == "move_branches")
            .count(),
        1
    );
    let again = site.pull(&repository).unwrap();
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
    let site = Site::new();
    let repository = site.cloned();
    let local = site.main(by("ana", "a.md", "a"));
    let _ = site.pull(&repository).unwrap();
    let rewritten = site.main(by("ana", "a.md", "b").from(Some(&site.trusted)));
    let staging = site.staging(by("ana", "s.md", "s").from(Some(&local)));
    let outcome = site.pull(&repository).unwrap();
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
    assert_eq!(repository.head(&site.names.main), Ok(Some(local)));
    assert_eq!(repository.head(&site.names.staging), Ok(Some(staging)));
    assert_eq!(outcome.working_copy, WorkingCopyUpdate::Unchanged);
}

#[test]
fn an_interrupted_update_is_finished_by_the_next_pull() {
    let site = Site::new();
    let repository = site.cloned();
    let main = site.main(by("ana", "a.md", "a"));
    repository.interrupt_next_update();
    assert!(matches!(site.pull(&repository), Err(GitError::Io { .. })));
    assert_eq!(
        site.pull(&repository).unwrap().working_copy,
        WorkingCopyUpdate::Finished { to: main }
    );
}

#[test]
fn changed_files_stop_the_working_copy_update() {
    let site = Site::new();
    let repository = site.cloned();
    let _ = site.main(by("ana", "a.md", "a"));
    repository.edit("site.toml", Some(b"edited"));
    assert_eq!(
        site.pull(&repository).err(),
        Some(GitError::WorkingCopyChanged {
            paths: vec!["site.toml".to_owned()]
        })
    );
}

#[test]
fn a_pull_needs_a_supported_source() {
    let site = Site::new();
    let repository = site.cloned();
    let calls = site.fakes.calls().len();
    let pulled = |source: Option<&RepositorySource>| {
        pull(
            &repository,
            source,
            &site.names.environments,
            &FakeCredentials::default(),
            &site.verification(&site.trusted, &site.metrics),
        )
        .err()
    };
    assert_eq!(pulled(None), Some(GitError::NoSource));
    let ssh = RepositorySource::Remote(RemoteAddress::parse("git@git.example:site.git").unwrap());
    assert!(matches!(
        pulled(Some(&ssh)),
        Some(GitError::UnsupportedRemote { .. })
    ));
    assert_eq!(site.fakes.calls().len(), calls);
}

#[test]
fn credentials_are_asked_for_only_when_the_remote_demands_them() {
    let site = Site::new();
    let https =
        RepositorySource::Remote(RemoteAddress::parse("https://git.example/site.git").unwrap());
    let remote = site.fakes.remote(&https);
    let commit = remote.commit(&site.names.main, &[("a", b"a")]);
    remote.require_token("right");
    let credentials = FakeCredentials::with_token("right");
    let (repository, _) = open_or_clone(
        &site.fakes,
        &settings(Some(https.clone()), &commit),
        &credentials,
        &site.metrics,
    )
    .unwrap();
    assert_eq!(credentials.asked(), 1);
    let refused = pull(
        &repository,
        Some(&https),
        &site.names.environments,
        &FakeCredentials::with_token("wrong"),
        &site.verification(&commit, &site.metrics),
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
    let settings = settings(None, &CommitId::from_bytes([1; 20]));
    assert_eq!(settings.site_directory().repository(), clone_path());
    assert_eq!(clone_path(), Path::new(abs("/site")).join("repository"));
}

#[test]
fn the_integrity_report_is_the_repository_s_for_the_site_s_environments() {
    let site = Site::new();
    let repository = site.cloned();
    let names = &site.names;
    let check = |trusted| {
        check_integrity(
            &repository,
            &names.environments,
            trusted,
            WorkingFiles::Read,
            &site.metrics,
        )
    };
    let sound = check(Some(&site.trusted)).unwrap();
    assert_eq!(
        sound.checked_out,
        Some(CheckedOut {
            branch: names.main.clone(),
            commit: site.trusted.clone()
        })
    );
    let heads: Vec<_> = sound
        .heads
        .iter()
        .map(|head| (head.environment.as_str(), head.commit.clone()))
        .collect();
    assert_eq!(
        heads,
        [
            ("production", Some(site.trusted.clone())),
            ("staging", None)
        ]
    );
    let missing = IntegrityProblem::MissingBranch {
        environment: EnvironmentName::new("staging").unwrap(),
        branch: names.staging.clone(),
    };
    assert_eq!(sound.problems, std::slice::from_ref(&missing));
    let unverified = IntegrityProblem::UnverifiedBranch {
        environment: EnvironmentName::new("production").unwrap(),
        branch: names.main.clone(),
        commit: site.trusted.clone(),
    };
    assert_eq!(check(None).unwrap().problems, [missing, unverified]);
    repository.lose(&site.trusted);
    repository.edit("site.toml", Some(b"edited"));
    let damaged = check(Some(&site.trusted)).unwrap();
    assert!(damaged.problems.contains(&IntegrityProblem::MissingObject {
        environment: EnvironmentName::new("production").unwrap(),
        object: site.trusted.object().clone(),
        kind: ObjectKind::Commit,
    }));
    assert!(damaged.problems.contains(&IntegrityProblem::ChangedFile {
        path: "site.toml".to_owned()
    }));
    site.fakes.fail(
        "verify",
        GitError::Io {
            path: clone_path(),
            reason: "unreadable".to_owned(),
        },
    );
    assert!(matches!(
        check(Some(&site.trusted)),
        Err(GitError::Io { .. })
    ));
}
