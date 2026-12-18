//! The read use cases against the fakes: an environment's head, listing, and reading by
//! environment name (FR-012 to FR-015).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use std::path::PathBuf;

use application::repository::{
    GitError, READ_LIMIT, SiteRepositories, SiteRepository, environment_head, list_environment,
    read_environment,
};
use domain::configuration::RepositorySource;
use domain::repository::{EntryKind, TreeEntry};
use support::abs;
use testkit::conformance::repository::Names;
use testkit::fakes::{FakeCredentials, FakeMetrics, FakeRepositories};

/// A clone whose `main` holds a few files, one of each kind, and whose `staging` is absent.
fn cloned(files: &[(&str, EntryKind, &[u8])]) -> (Names, impl SiteRepository + use<>) {
    let (_, names, repository) = cloned_with_fakes(files);
    (names, repository)
}

/// As [`cloned`], with the fakes.
fn cloned_with_fakes(
    files: &[(&str, EntryKind, &[u8])],
) -> (FakeRepositories, Names, impl SiteRepository + use<>) {
    let fakes = FakeRepositories::default();
    let names = Names::new().unwrap();
    let source = RepositorySource::Local(PathBuf::from(abs("/source")));
    let commit = fakes.remote(&source).commit_kinds(&names.main, files);
    let repository = fakes
        .clone_from(
            &source,
            &PathBuf::from(abs("/clone")),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    (fakes, names, repository)
}

#[test]
fn an_environment_s_head_is_its_branch_s_commit() {
    let (names, repository) = cloned(&[("a.md", EntryKind::File, b"a")]);
    let head = environment_head(&repository, &names.environments, "production").unwrap();
    assert_eq!(head.branch, names.main);
    assert_eq!(head.commit, repository.head(&names.main).unwrap());
    let staging = environment_head(&repository, &names.environments, "staging").unwrap();
    assert_eq!(staging.commit, None);
    let error = environment_head(&repository, &names.environments, "nowhere").unwrap_err();
    assert!(matches!(
        &error,
        GitError::UnknownEnvironment { environment, defined }
            if environment == "nowhere" && defined.len() == 2
    ));
}

#[test]
fn listing_and_reading_name_the_environment_and_the_path_in_every_error() {
    let (names, repository) = cloned(&[
        ("site.toml", EntryKind::File, b"title = 1\n"),
        ("content/post.md", EntryKind::File, b"post"),
        ("run.sh", EntryKind::ExecutableFile, b"#!"),
        ("link", EntryKind::Link, b"site.toml"),
    ]);
    let metrics = FakeMetrics::default();
    let environments = &names.environments;
    let list =
        |path: &str| list_environment(&repository, environments, "production", path, &metrics);
    let read =
        |path: &str| read_environment(&repository, environments, "production", path, &metrics);
    let names_of = |entries: Vec<TreeEntry>| -> Vec<String> {
        entries.into_iter().map(|entry| entry.name).collect()
    };
    assert_eq!(
        names_of(list("").unwrap()),
        ["content", "link", "run.sh", "site.toml"]
    );
    assert_eq!(names_of(list("content").unwrap()), ["post.md"]);
    assert_eq!(read("site.toml").unwrap(), b"title = 1\n");
    assert_eq!(read("run.sh").unwrap(), b"#!");
    assert!(matches!(
        read("link"),
        Err(GitError::NotAFile {
            kind: EntryKind::Link,
            ..
        })
    ));
    assert!(matches!(
        read("content"),
        Err(GitError::NotAFile {
            kind: EntryKind::Directory,
            ..
        })
    ));
    assert!(matches!(
        list("site.toml"),
        Err(GitError::NotADirectory {
            kind: EntryKind::File,
            ..
        })
    ));
    assert!(matches!(
        read("none.md"),
        Err(GitError::NotFound { environment, path }) if environment.as_str() == "production" && path == "none.md"
    ));
    for refused in [
        "/abs",
        "../up",
        "a/./b",
        "a//b",
        ".git/config",
        &"x".repeat(5000),
    ] {
        assert!(
            matches!(
                read(refused),
                Err(GitError::RefusedPath { environment, path, .. })
                    if environment.as_str() == "production" && path == refused
            ),
            "{refused}"
        );
        assert!(matches!(list(refused), Err(GitError::RefusedPath { .. })));
    }
    assert!(matches!(
        read_environment(&repository, environments, "staging", "site.toml", &metrics),
        Err(GitError::MissingBranch { environment, branch })
            if environment.as_str() == "staging" && branch == names.staging
    ));
    assert!(matches!(
        list_environment(&repository, environments, "nowhere", "", &metrics),
        Err(GitError::UnknownEnvironment { .. })
    ));
}

#[test]
fn reads_are_limited_to_read_limit() {
    let limit = usize::try_from(READ_LIMIT).unwrap();
    let largest = vec![b'x'; limit];
    let over = vec![b'x'; limit + 1];
    let (names, repository) = cloned(&[
        ("largest.bin", EntryKind::File, &largest),
        ("over.bin", EntryKind::File, &over),
    ]);
    let metrics = FakeMetrics::default();
    let read = |path: &str| {
        read_environment(
            &repository,
            &names.environments,
            "production",
            path,
            &metrics,
        )
    };
    assert_eq!(read("largest.bin").unwrap().len(), limit);
    assert!(matches!(
        read("over.bin"),
        Err(GitError::TooLarge { size, limit: given, .. })
            if size == READ_LIMIT + 1 && given == READ_LIMIT
    ));
}

#[test]
fn a_failure_to_read_the_repository_is_passed_through() {
    let (fakes, names, repository) = cloned_with_fakes(&[("a.md", EntryKind::File, b"a")]);
    let metrics = FakeMetrics::default();
    for operation in ["list", "read"] {
        fakes.fail(
            operation,
            GitError::Damaged {
                reason: "broken".to_owned(),
            },
        );
    }
    assert!(matches!(
        read_environment(
            &repository,
            &names.environments,
            "production",
            "a.md",
            &metrics
        ),
        Err(GitError::Damaged { .. })
    ));
    assert!(matches!(
        list_environment(&repository, &names.environments, "production", "", &metrics),
        Err(GitError::Damaged { .. })
    ));
}

#[test]
fn errors_found_outside_the_use_cases_have_their_own_kinds() {
    let no_repository = GitError::NoRepository {
        path: PathBuf::from(abs("/site/repository")),
    };
    let certificate = GitError::InvalidCertificate {
        reason: "no PEM certificate found".to_owned(),
    };
    assert_eq!(no_repository.kind(), "no_repository");
    assert_eq!(certificate.kind(), "invalid_certificate");
    assert!(certificate.to_string().contains("no PEM certificate found"));
}
