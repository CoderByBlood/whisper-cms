//! Contract tests of starting a server (specs/018-server-runtime research R4, FR-001 to FR-006,
//! FR-009).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use application::configuration::{ProblemCode, SourceFile};
use application::content::Formats;
use application::index::{ContentIndex, IndexError, RebuildError};
use application::repository::GitError;
use application::serving::{
    IndexUse, StartError, StartPorts, StartStep, StartWarning, Started, start,
};
use domain::configuration::{
    EnvironmentName, InstanceSettings, RepositorySource, ServerSettings, SiteDirectory,
};
use domain::repository::RefusalReason;
use testkit::fakes::{
    FakeCredentials, FakeFrontMatter, FakeIndex, FakeIndexStore, FakeMarkup, FakePolicyEngine,
    FakeSignatures,
};

use crate::signed::{Site, by, clone_path, source};
use crate::support::{abs, entry, replace, site_entries, site_table, table, text};

/// A `site.toml` titled `title`, with the environment `production` alone.
fn site_toml(title: &str) -> SourceFile {
    let mut site = site_table();
    replace(&mut site, "title", entry(3, "title", text(title)));
    let mut entries = site_entries();
    replace(&mut entries, "site", entry(2, "site", table(site)));
    let only = table(vec![entry(7, "production", text("main"))]);
    replace(&mut entries, "environments", entry(6, "environments", only));
    crate::support::file("site.toml", entries)
}

/// An instance of the signed site, whose trusted commit holds `title = 1\n` as its `site.toml`.
struct Instance {
    site: Site,
    store: FakeIndexStore,
    front_matter: FakeFrontMatter,
    source: Option<RepositorySource>,
    environment: Option<&'static str>,
}

type Outcome = Result<Started<FakeIndex, Vec<String>>, StartError>;

impl Instance {
    fn new() -> Self {
        Self::of(Site::new())
    }

    fn of(mut site: Site) -> Self {
        site.files = site
            .files
            .with_document("title = 1\n", site_toml("Committed").root)
            .with_document("second", site_toml("Second").root)
            .with_file(
                &clone_path().join("site.toml"),
                site_toml("Checked out").root,
            );
        Self {
            site,
            store: FakeIndexStore::default(),
            front_matter: FakeFrontMatter::default(),
            source: Some(source()),
            environment: Some("production"),
        }
    }

    /// The same instance, whose checked-out `site.toml` is `document`.
    fn checked_out(mut self, document: SourceFile) -> Self {
        let path = clone_path().join("site.toml");
        self.site.files = self.site.files.with_file(&path, document.root);
        self
    }

    fn settings(&self) -> InstanceSettings {
        let directory = SiteDirectory::new(PathBuf::from(abs("/site"))).unwrap();
        InstanceSettings::new(directory, self.source.clone())
            .with_trusted_commit(Some(self.site.trusted.clone()))
            .with_server(ServerSettings {
                environment: self
                    .environment
                    .map(|name| EnvironmentName::new(name).unwrap()),
                ..ServerSettings::default()
            })
    }

    /// Starts with `settings`, and gives the steps and warnings told, in order.
    fn start_with(&self, settings: &InstanceSettings) -> (Outcome, Vec<String>) {
        let mut told = Vec::new();
        let started = start(
            &StartPorts {
                repositories: &self.site.fakes,
                verifier: &FakeSignatures,
                files: &self.site.files,
                engine: &FakePolicyEngine::default(),
                formats: Formats {
                    front_matter: &self.front_matter,
                    markup: &FakeMarkup,
                },
                store: &self.store,
                metrics: &self.site.metrics,
            },
            settings,
            |_| FakeCredentials::default(),
            |step| told.push(shown(step)),
        );
        (started, told)
    }

    /// Starts with the instance's settings.
    fn start(&self) -> (Outcome, Vec<String>) {
        self.start_with(&self.settings())
    }

    fn started(&self) -> Started<FakeIndex, Vec<String>> {
        self.start().0.unwrap()
    }

    fn error(&self) -> StartError {
        self.start().0.unwrap_err()
    }
}

fn shown(step: StartStep<'_>) -> String {
    match step {
        StartStep::Repository {
            environment,
            branch,
            commit,
        } => format!("repository {environment} {branch} {commit}"),
        StartStep::Integrity => "integrity".to_owned(),
        StartStep::Configuration => "configuration".to_owned(),
        StartStep::Content { build, index } => format!("content {} {index:?}", build.commit),
        StartStep::Warning(StartWarning::RemoteUnavailable(error)) => {
            format!("remote {}", error.kind())
        }
        StartStep::Warning(StartWarning::Refused(update)) => {
            let reason = update.refusal.as_ref().map(|refusal| refusal.reason.kind());
            format!("refused {} {reason:?}", update.environment)
        }
    }
}

#[test]
fn a_first_start_clones_and_indexes_and_a_second_reuses_both() {
    let instance = Instance::new();
    let commit = instance.site.main(by("ana", "site.toml", "second"));
    let (first, told) = instance.start();
    let first = first.unwrap();
    let expected = |index| {
        [
            format!("repository production main {commit}"),
            "integrity".to_owned(),
            "configuration".to_owned(),
            format!("content {commit} {index}"),
        ]
    };
    assert_eq!(told, expected("Built"));
    assert_eq!(first.state.commit, commit);
    assert_eq!(first.state.environment.as_str(), "production");
    // The commit's, not the checked-out file's.
    assert_eq!(first.site.title().as_str(), "Second");
    assert_eq!(first.index.build().commit, commit);
    assert_eq!(first.policy.files.len(), 3);
    assert!(instance.site.fakes.calls().contains(&"clone"));

    let (second, told) = instance.start();
    assert_eq!(told, expected("Reused"));
    assert_eq!(second.unwrap().state, first.state);
    assert_eq!(instance.store.commits(), 1);
}

#[test]
fn a_start_brings_the_site_up_to_date_and_the_fingerprint_says_so() {
    let instance = Instance::new();
    let first = instance.started().state;
    assert_eq!(first.commit, instance.site.trusted);
    let commit = instance.site.main(by("ana", "media/a.txt", "a"));
    let second = instance.started().state;
    assert_eq!(second.commit, commit);
    assert_ne!(second.fingerprint, first.fingerprint);
    // An index of another commit is replaced.
    assert_eq!(instance.store.commits(), 2);
}

#[test]
fn without_a_configured_remote_nothing_is_contacted() {
    let mut instance = Instance::new();
    let before = instance.started().state;
    instance.source = None;
    let _ = instance.site.main(by("ana", "media/a.txt", "a"));
    let called = instance.site.fakes.calls().len();
    let (started, told) = instance.start();
    assert_eq!(started.unwrap().state, before);
    assert_eq!(told.len(), 4);
    let calls = instance.site.fakes.calls().split_off(called);
    assert!(
        !calls.contains(&"fetch") && !calls.contains(&"clone"),
        "{calls:?}"
    );
}

#[test]
fn a_remote_that_cannot_be_used_stops_only_a_first_start() {
    type Break = fn(&Site);
    let breaks: [(Break, &str); 2] = [
        (|site| site.remote().set_unreachable(true), "unreachable"),
        (
            |site| site.remote().require_token("secret"),
            "credentials_refused",
        ),
    ];
    for (broken, kind) in breaks {
        let instance = Instance::new();
        broken(&instance.site);
        assert_eq!(instance.error().kind(), kind);
        assert!(!instance.site.fakes.calls().contains(&"fetch"));

        let instance = Instance::new();
        let before = instance.started().state;
        broken(&instance.site);
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().state, before);
        assert_eq!(told.first(), Some(&format!("remote {kind}")));
        assert_eq!(told.len(), 5);
    }
}

#[test]
fn a_refused_commit_is_told_and_the_last_verified_one_served() {
    let instance = Instance::new();
    let verified = instance.site.main(by("ana", "media/a.txt", "a"));
    let _ = instance.site.main(by("mallory", "media/a.txt", "b"));
    let (started, told) = instance.start();
    assert_eq!(started.unwrap().state.commit, verified);
    let reason = RefusalReason::UnknownSigner.kind();
    assert_eq!(told[0], format!("refused production Some({reason:?})"));

    // A branch whose history was rewritten stays too.
    let instance = Instance::new();
    let verified = instance.site.main(by("ana", "media/a.txt", "a"));
    assert_eq!(instance.started().state.commit, verified);
    let _ = instance.site.remote().rewrite(&instance.site.names.main);
    let (started, told) = instance.start();
    assert_eq!(started.unwrap().state.commit, verified);
    assert_eq!(told[0], "refused production None");
}

#[test]
fn the_environment_is_the_one_named_or_the_only_one() {
    let both = crate::support::file("site.toml", site_entries());
    let mut instance = Instance::new().checked_out(both);
    let staged = instance.site.staging(by("ana", "site.toml", "second"));
    // Not the branch that is checked out.
    instance.environment = Some("staging");
    let started = instance.started();
    assert_eq!(started.state.commit, staged);
    assert_eq!(started.site.title().as_str(), "Second");

    instance.environment = Some("test");
    assert_eq!(instance.error().kind(), "unknown_environment");
    instance.environment = None;
    let error = instance.error();
    assert_eq!(error.kind(), "environment_required");
    let message = error.to_string();
    assert!(message.contains("(production, staging)"), "{message}");

    let mut instance = Instance::new();
    instance.environment = None;
    assert_eq!(instance.started().state.environment.as_str(), "production");
}

#[test]
fn an_environment_without_a_branch_is_not_served() {
    let both = crate::support::file("site.toml", site_entries());
    let mut instance = Instance::new().checked_out(both);
    instance.environment = Some("staging");
    assert!(matches!(
        instance.error(),
        StartError::Git(GitError::MissingBranch { .. })
    ));
}

#[test]
fn a_damaged_repository_is_not_served() {
    let instance = Instance::new();
    let _ = instance.started();
    instance
        .site
        .fakes
        .repository(&clone_path())
        .edit("policy/roles.toml", Some(b"changed"));
    let error = instance.error();
    let (_, told) = instance.start();
    assert!(
        told.iter().all(|step| step.starts_with("repository")),
        "{told:?}"
    );
    let StartError::Damaged(report) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(report.problems.len(), 1);
    assert_eq!(error.kind(), "not_sound");
    assert_eq!(error.to_string(), "the repository is not sound");
}

#[test]
fn an_invalid_configuration_or_policy_is_not_served() {
    let code = |invalid: &application::configuration::Invalid| {
        let mut problems = invalid
            .files
            .iter()
            .flat_map(|(_, problems)| problems.iter());
        problems.next().map(|problem| problem.code)
    };
    // Checked out, where the environments are read.
    let empty = crate::support::file("site.toml", vec![]);
    let error = Instance::new().checked_out(empty).error();
    let StartError::Configuration(invalid) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(code(invalid), Some(ProblemCode::MissingSetting));
    assert_eq!(error.kind(), "invalid");
    assert!(error.to_string().contains("configuration"));

    // Committed.
    let instance = Instance::new();
    let _ = instance.site.main(by("ana", "site.toml", "not a document"));
    assert!(matches!(instance.error(), StartError::Configuration(_)));

    let instance = Instance::of(Site::with_people("not a document"));
    let error = instance.error();
    assert!(matches!(error, StartError::Policy(_)), "{error:?}");
    assert_eq!(error.kind(), "invalid");
    assert!(error.to_string().contains("policy"));
}

#[test]
fn invalid_content_is_not_served_and_the_index_stays() {
    let instance = Instance::new();
    let _ = instance.started();
    let _ = instance
        .site
        .main(by("ana", "content/posts/a.md", "---\nx\n---\n"));
    let error = instance.error();
    assert!(
        matches!(error, StartError::Index(RebuildError::Invalid(_))),
        "{error:?}"
    );
    assert_eq!(error.kind(), "invalid");
    assert_eq!(instance.store.commits(), 1);
}

#[test]
fn an_index_that_cannot_be_used_is_replaced_and_one_in_use_is_not() {
    let built = Instance::new();
    let index = built.started().index.build().clone();
    let stale = application::index::IndexBuild {
        schema_version: index.schema_version + 1,
        ..index.clone()
    };
    let other = application::index::IndexBuild {
        zone: domain::configuration::TimeZoneName::utc(),
        ..index
    };
    for store in [
        FakeIndexStore::default().with_index(stale, &[]),
        FakeIndexStore::default().with_index(other, &[]),
        FakeIndexStore::default().damaged(),
    ] {
        let mut instance = Instance::new();
        instance.store = store;
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().state, built.started().state);
        assert!(
            told[3].ends_with(&format!("{:?}", IndexUse::Built)),
            "{told:?}"
        );
    }
    let mut instance = Instance::new();
    instance.store = FakeIndexStore::default().held_by_another_process();
    let error = instance.error();
    assert_eq!(
        error,
        StartError::Index(RebuildError::Index(IndexError::InUse))
    );
    assert_eq!(error.kind(), "in_use");
}

#[test]
fn without_a_trusted_commit_nothing_is_opened() {
    let instance = Instance::new();
    let settings = instance.settings().with_trusted_commit(None);
    let (started, _) = instance.start_with(&settings);
    assert_eq!(
        started.unwrap_err(),
        StartError::Git(GitError::NoTrustedCommit)
    );
    assert_eq!(instance.site.fakes.calls(), [] as [&str; 0]);
}

/// Every call that a start makes of the repository may fail: it then ends with that error.
#[test]
fn every_failure_of_the_repository_ends_the_start() {
    let prepared = || {
        let instance = Instance::new();
        let _ = instance.started();
        let _ = instance.site.main(by("ana", "media/a.txt", "a"));
        let called = instance.site.fakes.calls().len();
        (instance, called)
    };
    let (instance, called) = prepared();
    let _ = instance.started();
    let calls = instance.site.fakes.calls().split_off(called);
    for source in [Some(source()), None] {
        for (index, operation) in calls.iter().enumerate() {
            let (mut instance, _) = prepared();
            instance.source = source.clone();
            instance.site.fakes.fail_after(
                index,
                GitError::Io {
                    path: PathBuf::from("broken"),
                    reason: "broken".to_owned(),
                },
            );
            let (started, told) = instance.start();
            // Without a remote there are fewer calls, so a later failure is never reached.
            assert!(
                source.is_none() || started.is_err(),
                "{index} {operation}: {told:?}"
            );
        }
    }
}
