//! Contract tests of starting a server (specs/018-server-runtime research R4, FR-001 to FR-006,
//! FR-009).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use application::configuration::{Node, Position, ProblemCode, SourceFile, Value};
use application::content::Formats;
use application::extensions::{Invocation, LoadedExtensions};
use application::index::{ContentIndex, IndexError, IndexStore as _, RebuildError};
use application::repository::GitError;
use application::serving::{
    FormerSite, IndexUse, StartError, StartPorts, StartStep, StartWarning, Started, former_site,
    start,
};
use application::templates::TemplateEngine;
use domain::configuration::{
    EnvironmentName, InstanceSettings, RepositorySource, ServerSettings, SiteDirectory,
};
use domain::extension::{Capability, Ending, Need};
use domain::repository::{CommitId, EntryKind, RefusalReason};
use domain::template::TemplateName;
use testkit::fakes::{
    FakeCommit, FakeCompiled, FakeCredentials, FakeFrontMatter, FakeIndex, FakeIndexStore,
    FakeMarkup, FakeModuleReader, FakePolicyEngine, FakeSandbox, FakeSignatures, FakeTemplates,
};
use testkit::packages::{Package, document, modules};

use crate::history::post;
use crate::live_look::written;
use crate::signed::{Site, by, clone_path, key as signer, source};
use crate::support::packages;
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
    sandbox: FakeSandbox,
    templates: FakeTemplates,
    source: Option<RepositorySource>,
    environment: Option<&'static str>,
}

/// A commit by `ana` that installs the gallery of `acme`, signed with the key of `who`.
fn gallery(version: &str, who: &str) -> FakeCommit {
    let package = Package::plugin("acme/gallery", version).signed_for_fakes(&signer(who));
    installed("acme/gallery", &package)
}

/// A commit by `ana` with `package` in the folder of the extension `id`.
fn installed(id: &str, package: &Package) -> FakeCommit {
    let files = package.files().iter();
    files
        .fold(FakeCommit::default(), |commit, (path, bytes)| {
            let path = format!("extensions/{id}/{path}");
            commit.entry(&path, EntryKind::File, bytes)
        })
        .signed_by(&signer("ana"))
}

/// The ports of the instance `$instance`, with the store `$store`.
macro_rules! ports {
    ($instance:expr, $store:expr) => {
        StartPorts {
            repositories: &$instance.site.fakes,
            verifier: &FakeSignatures,
            files: &$instance.site.files,
            engine: &FakePolicyEngine::default(),
            formats: Formats {
                front_matter: &$instance.front_matter,
                markup: &FakeMarkup,
            },
            // A module that handles events, which packages that subscribe to events have.
            modules: &FakeModuleReader::default()
                .shaping(&modules::echoing(1), modules::echoing_shape()),
            sandbox: &$instance.sandbox,
            store: $store,
            metrics: &$instance.site.metrics,
            templates: &$instance.templates,
        }
    };
}

type Ready = Started<FakeIndex, Vec<String>, Vec<u8>, FakeCompiled>;
type Outcome = Result<Ready, StartError>;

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
            sandbox: FakeSandbox::default(),
            templates: FakeTemplates::default(),
            source: Some(source()),
            environment: Some("production"),
        }
    }

    /// An instance whose policy trusts the publisher `acme`.
    fn with_publisher() -> Self {
        let mut instance = Self::new();
        let key = Node {
            position: Position::new(5, 1),
            value: text(&signer("acme").to_string()),
        };
        let acme = table(vec![entry(5, "keys", Value::Array(vec![key]))]);
        let root = table(vec![
            entry(1, "schema", Value::Integer(1)),
            entry(2, "kind", text("publishers")),
            entry(4, "publishers", table(vec![entry(4, "acme", acme)])),
        ]);
        let root = Node {
            position: Position::new(1, 1),
            value: root,
        };
        instance.site.files = instance
            .site
            .files
            .with_document("publishers", root)
            .with_flat_documents();
        let _ = instance
            .site
            .main(by("ana", "policy/publishers.toml", "publishers"));
        instance
    }

    /// Makes the commit's site name `theme`.
    fn names(&self, theme: &str) {
        let mut entries = site_toml("Committed").root;
        if let Value::Table(entries) = &mut entries.value
            && let Some((_, site)) = entries.iter_mut().find(|(key, _)| key.name == "site")
            && let Value::Table(site) = &mut site.value
        {
            site.push(entry(5, "theme", text(theme)));
        }
        self.site.files.register("title = 1\n", entries);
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
            &ports!(self, &self.store),
            settings,
            |_| FakeCredentials::default(),
            |step| told.push(shown(&step)),
        );
        (started, told)
    }

    /// The content of `commit`, built into `store`.
    fn former(
        &self,
        commit: &CommitId,
        store: &FakeIndexStore,
    ) -> Result<FormerSite<FakeIndex>, Box<StartError>> {
        let clone = self.site.fakes.repository(&clone_path());
        former_site(&ports!(self, store), &clone, commit).map_err(Box::new)
    }

    /// Brings what the remote has, as somebody does with `whisper pull`: a start does not.
    fn pull(&self) {
        let clone = self.site.fakes.repository(&clone_path());
        let _ = self.site.pull(&clone).unwrap();
    }

    /// The same, and then a start.
    fn pulled(&self) -> Ready {
        self.pull();
        self.started()
    }

    /// Starts with the instance's settings.
    fn start(&self) -> (Outcome, Vec<String>) {
        self.start_with(&self.settings())
    }

    fn started(&self) -> Ready {
        self.start().0.unwrap()
    }

    fn error(&self) -> StartError {
        self.start().0.unwrap_err()
    }
}

fn shown(step: &StartStep<'_, Vec<u8>, FakeCompiled>) -> String {
    match step {
        StartStep::Repository {
            environment,
            branch,
            commit,
        } => format!("repository {environment} {branch} {commit}"),
        StartStep::Integrity => "integrity".to_owned(),
        StartStep::Configuration => "configuration".to_owned(),
        StartStep::Extensions(found) => {
            format!("extensions {} {}", found.loaded.len(), found.refused.len())
        }
        StartStep::Theme { named, extensions } => {
            let named = named.map_or_default(ToString::to_string);
            format!("theme {named} of {}", extensions.loaded.len())
        }
        StartStep::Content { build, index } => format!("content {} {index:?}", build.commit),
        StartStep::Warning(StartWarning::Refused(update)) => {
            let reason = update.refusal.as_ref().map(|refusal| refusal.reason.kind());
            format!("refused {} {reason:?}", update.environment)
        }
        StartStep::Warning(StartWarning::Extension(package)) => {
            format!("{} {}", package.place, package.reason)
        }
        StartStep::Warning(StartWarning::EventsLeftOut(left)) => {
            let events: Vec<_> = left.events.iter().map(|event| event.as_str()).collect();
            format!("{} left out {}", left.extension, events.join(" "))
        }
        StartStep::Warning(StartWarning::PluginEventLeftOut(unfit)) => {
            format!("{} without {}", unfit.subscriber, unfit.event)
        }
        StartStep::Warning(StartWarning::Settings(problem)) => {
            format!("{} {}", problem.file.display(), problem.code)
        }
        StartStep::Warning(StartWarning::SettingsNotInstalled(notice)) => {
            format!("{} {}", notice.file.display(), notice.code)
        }
        StartStep::Warning(StartWarning::MenusLeadNowhere(missing)) => {
            format!("menus {missing:?}")
        }
        StartStep::Warning(StartWarning::WidgetsNotShown(unshown)) => {
            let unshown = unshown.iter().map(|(at, why)| format!("{at} {why}"));
            unshown.collect::<Vec<_>>().join(", ")
        }
        StartStep::Warning(StartWarning::ComponentsNotShown(uses)) => {
            format!("components {} {}", uses.mistakes, uses.missing)
        }
        StartStep::Warning(StartWarning::LibraryNotUsable(one)) => {
            format!("library {} {}: {}", one.source, one.files, one.why)
        }
        StartStep::Warning(StartWarning::Theme { theme, why }) => format!("{theme} {why:?}"),
        StartStep::Warning(StartWarning::RoutesHidden { theme, routes }) => {
            let routes: Vec<_> = routes.iter().map(ToString::to_string).collect();
            format!("{theme} hidden {}", routes.join(", "))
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
            "extensions 0 0".to_owned(),
            "theme  of 0".to_owned(),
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
fn another_commit_is_served_once_it_was_pulled_and_the_fingerprint_says_so() {
    let instance = Instance::new();
    let first = instance.started().state;
    assert_eq!(first.commit, instance.site.trusted);
    let commit = instance.site.main(by("ana", "media/a.txt", "a"));
    let second = instance.pulled().state;
    assert_eq!(second.commit, commit);
    assert_ne!(second.fingerprint, first.fingerprint);
    // An index of another commit is replaced.
    assert_eq!(instance.store.commits(), 2);
}

/// Changes the posts `names` of the site of `instance` to `text`.
fn posts(instance: &Instance, names: &[&str], text: &str) -> CommitId {
    let first = by("ana", "README.md", text);
    instance.site.main(names.iter().fold(first, |commit, name| {
        written(&instance.front_matter, commit, name, &post(name, text))
    }))
}

/// Starts `instance`, and gives the commit that is served and what became of the index. It is as if it was built from
/// the beginning.
fn used(instance: &mut Instance) -> (CommitId, String) {
    let calls = instance.site.fakes.calls();
    if calls.contains(&"clone") {
        instance.pull();
    }
    let (started, told) = instance.start();
    let started = started.unwrap();
    let store = std::mem::take(&mut instance.store);
    let whole = instance.started();
    instance.store = store;
    assert_eq!(started.index.build().digest, whole.index.build().digest);
    assert_eq!(started.state, whole.state);
    let word = told.last().unwrap().rsplit(' ').next().unwrap().to_owned();
    (started.state.commit, word)
}

/// The index of an earlier commit is only brought to the present one if nothing but content differs
/// (specs/039-live-content-updates FR-016).
#[test]
fn an_index_with_the_same_configuration_is_updated_and_any_other_built_anew() {
    let mut instance = Instance::new();
    let word = |word: &str| word.to_owned();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let first = posts(&instance, &names, "1\n");
    assert_eq!(used(&mut instance), (first, word("Built")));
    let second = posts(&instance, &["c"], "2\n");
    assert_eq!(used(&mut instance), (second, word("Updated")));
    let nothing = instance.site.main(by("ana", "README.md", "another"));
    assert_eq!(used(&mut instance), (nothing, word("Updated")));
    // Content and configuration in one commit.
    let commit = by("ana", "site.toml", "second");
    let commit = written(&instance.front_matter, commit, "d", &post("d", "2\n"));
    let configured = instance.site.main(commit);
    assert_eq!(used(&mut instance), (configured, word("Built")));
    // So much that an update would not be faster.
    let many = posts(&instance, &names, "3\n");
    assert_eq!(used(&mut instance), (many, word("Built")));
    // The commit of the index is gone.
    let mut other = Instance::new();
    other.store = instance.store.clone();
    let (started, told) = other.start();
    assert!(started.is_ok() && told[5].ends_with("Built"), "{told:?}");
}

#[test]
fn only_a_first_start_contacts_the_remote() {
    let mut instance = Instance::new();
    let before = instance.started().state;
    assert!(instance.site.fakes.calls().contains(&"fetch"));
    let _ = instance.site.main(by("ana", "media/a.txt", "a"));
    for _ in 0..2 {
        let called = instance.site.fakes.calls().len();
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().state, before);
        assert_eq!(told.len(), 6);
        let calls = instance.site.fakes.calls().split_off(called);
        for call in ["fetch", "clone", "remote_heads"] {
            assert!(!calls.contains(&call), "{calls:?}");
        }
        // Without a remote it is the same.
        instance.source = None;
    }
}

/// An error that ends a start wherever it happens.
fn unfit() -> GitError {
    GitError::Io {
        path: clone_path(),
        reason: "the machine was switched off".to_owned(),
    }
}

/// A first start that ends after it cloned is gone on with, however often, so that not the trusted commit is served.
#[test]
fn a_first_start_that_was_ended_is_gone_on_with() {
    let instance = Instance::new();
    let commit = instance.site.main(by("ana", "media/a.txt", "a"));
    for operation in ["fetch", "move_branches", "finish"] {
        instance.site.fakes.fail(operation, unfit());
        assert_eq!(instance.error().kind(), "io", "{operation}");
    }
    assert_eq!(instance.started().state.commit, commit);
    let clones = instance.site.fakes.calls().into_iter();
    assert_eq!(clones.filter(|call| *call == "clone").count(), 1);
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
        assert_eq!(told.len(), 6);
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

    // A branch whose history was rewritten before a first start was finished stays too.
    let instance = Instance::new();
    let verified = instance.site.main(by("ana", "media/a.txt", "a"));
    instance.site.fakes.fail("finish", unfit());
    assert_eq!(instance.error().kind(), "io");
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
    instance.pull();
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
        ..index.clone()
    };
    // Those of a plugin that the site no longer has (specs/036-content-components research R9).
    let components = application::index::IndexBuild {
        components: testkit::components::of_plugins(&["acme/shop"]).digest(),
        ..other.clone()
    };
    let components = application::index::IndexBuild {
        zone: index.zone,
        ..components
    };
    for store in [
        FakeIndexStore::default().with_index(components, &[]),
        FakeIndexStore::default().with_index(stale, &[]),
        FakeIndexStore::default().with_index(other, &[]),
        FakeIndexStore::default().damaged(),
    ] {
        let mut instance = Instance::new();
        instance.store = store;
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().state, built.started().state);
        assert!(
            told[5].ends_with(&format!("{:?}", IndexUse::Built)),
            "{told:?}"
        );
    }
    let mut instance = Instance::new();
    instance.store = FakeIndexStore::default().being_rebuilt();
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
        let instance = Instance::with_publisher();
        let _ = instance.started();
        let _ = instance.site.main(gallery("1.0.0", "acme"));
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

/// What a server served before is there again, with the configuration that it had, and what is served is left alone
/// (specs/039-live-content-updates FR-028).
#[test]
fn the_content_of_a_former_commit_is_that_of_a_start_then() {
    let instance = Instance::with_publisher();
    let _ = instance.site.main(gallery("1.0.0", "acme"));
    let first = posts(&instance, &["a", "b"], "1\n");
    let then = instance.started();
    let commit = by("ana", "site.toml", "second");
    let commit = written(&instance.front_matter, commit, "a", &post("a", "2\n"));
    let _ = instance.site.main(commit);
    let now = instance.pulled();
    let runs = instance.sandbox.prepared().len();

    let store = FakeIndexStore::default();
    let former = instance.former(&first, &store).unwrap();
    assert_eq!(former.index.build(), then.index.build());
    assert_ne!(former.index.build().digest, now.index.build().digest);
    let moment = jiff::Timestamp::from_second(crate::history::START).unwrap();
    let published = former.published(&FakeMarkup, moment);
    assert_eq!(published.visitors.posts(0, 9).unwrap().len(), 2);
    let served = instance.store.open().unwrap();
    assert_eq!(served.build(), now.index.build());
    // No code of an extension ran for it.
    assert_eq!(instance.sandbox.prepared().len(), runs);

    // It can be gone, or be of no use.
    let gone = CommitId::from_bytes([9; 20]);
    assert!(instance.former(&gone, &store).is_err());
    let busy = FakeIndexStore::default().being_rebuilt();
    assert_eq!(
        instance.former(&first, &busy).err(),
        Some(Box::new(StartError::Index(RebuildError::Index(
            IndexError::InUse
        ))))
    );
}

/// Every call that this makes of the repository may fail too.
#[test]
fn every_failure_of_the_repository_ends_reading_a_former_commit() {
    let instance = Instance::with_publisher();
    let commit = instance.site.main(gallery("1.0.0", "acme"));
    let _ = instance.started();
    let former = || instance.former(&commit, &FakeIndexStore::default());
    let called = instance.site.fakes.calls().len();
    assert!(former().is_ok());
    let calls = instance.site.fakes.calls().split_off(called);
    assert_ne!(calls, [] as [&str; 0]);
    for (index, operation) in calls.iter().enumerate() {
        let broken = GitError::Io {
            path: PathBuf::from("broken"),
            reason: "broken".to_owned(),
        };
        instance.site.fakes.fail_after(index, broken);
        assert!(former().is_err(), "{index} {operation}");
    }
}

/// specs/020-extension-packages US2: the commit's packages, by the commit's policy.
#[test]
fn installed_extensions_are_checked_and_one_that_is_refused_is_told() {
    let instance = Instance::with_publisher();
    let none = instance.started();
    assert_eq!(none.extensions, LoadedExtensions::default());
    assert_eq!(instance.sandbox.prepared(), Vec::<Vec<u8>>::new());
    assert_eq!(instance.sandbox.runs(), []);

    let _ = instance.site.main(gallery("1.0.0", "acme"));
    instance.pull();
    let (first, told) = instance.start();
    let first = first.unwrap();
    assert_eq!(told[3], "extensions 1 0");
    assert_eq!(told.len(), 6);
    let version = |started: &Ready| {
        let package = started.extensions.loaded.first();
        package.map(|one| one.package.manifest().version.to_string())
    };
    assert_eq!(version(&first).as_deref(), Some("1.0.0"));

    // A changed file, then a key that is not the publisher's: the site is served without it.
    let changed = by("ana", "extensions/acme/gallery/module.wasm", "changed");
    let path = "extensions/acme/gallery";
    for (commit, reason) in [
        (changed, "changed-file"),
        (gallery("2.0.0", "ana"), "untrusted-key"),
    ] {
        let _ = instance.site.main(commit);
        instance.pull();
        let (started, told) = instance.start();
        let extensions = started.unwrap().extensions;
        assert_eq!(told[3..5], ["extensions 0 1", &format!("{path} {reason}")]);
        assert_eq!(extensions.refused[0].reason.as_str(), reason);
        assert_ne!(extensions.refused[0].message(), "");
    }

    // Others are not affected, and what is checked out plays no part.
    let other = Package::plugin("acme/other", "1.0.0").signed_for_fakes(&signer("acme"));
    let _ = instance.site.main(installed("acme/other", &other));
    let started = instance.pulled();
    assert_eq!(started.extensions.loaded.len(), 1);
    assert_eq!(started.extensions.refused.len(), 1);
}

/// The fingerprint of a state is made of the digest of the extensions too, whatever the commit.
#[test]
fn what_is_loaded_and_why_not_changes_the_fingerprint_of_the_extensions() {
    let extensions = |commits: Vec<FakeCommit>| {
        let instance = Instance::with_publisher();
        for commit in commits {
            let _ = instance.site.main(commit);
        }
        instance.started().extensions.fingerprint()
    };
    let changed = || by("ana", "extensions/acme/gallery/module.wasm", "changed");
    let states = [
        extensions(vec![]),
        extensions(vec![gallery("1.0.0", "acme")]),
        extensions(vec![gallery("1.0.1", "acme")]),
        extensions(vec![gallery("1.0.0", "ana")]),
        extensions(vec![gallery("1.0.0", "acme"), changed()]),
    ];
    let different: std::collections::HashSet<_> = states.iter().collect();
    assert_eq!(different.len(), states.len());
}

/// specs/022-event-bus-phases US4: a plugin that does without `observe-requests` is loaded without
/// the events of requests, and the start tells which it does not get.
#[test]
fn subscriptions_that_are_not_granted_what_they_need_are_told_of() {
    let instance = Instance::with_publisher();
    let package = Package::plugin("acme/a", "1.0.0")
        .subscribing(&["request.received", "system.started"])
        .requesting(Capability::Log, Need::Optional)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .signed_for_fakes(&signer("acme"));
    let _ = instance.site.main(installed("acme/a", &package));
    let (started, told) = instance.start();
    assert_eq!(started.unwrap().extensions.loaded.len(), 1);
    assert_eq!(
        told[3..5],
        ["extensions 1 0", "acme/a left out request.received"]
    );
}

/// specs/021-extension-sandbox-host US1, US2: an extension that fails when it is tried, and one that
/// lacks what it requires, keep nothing from starting.
#[test]
fn an_extension_that_cannot_be_started_is_left_out() {
    let mut instance = Instance::with_publisher();
    let faulty = &packages::module("faulty");
    instance.sandbox =
        FakeSandbox::default().running(faulty, [Invocation::ended(Ending::OutOfWork)]);
    let signed = |package: Package| package.signed_for_fakes(&signer("acme"));
    let a = signed(Package::plugin("acme/a", "1.0.0").with("module.wasm", faulty));
    let b = signed(Package::plugin("acme/b", "1.0.0").requesting(Capability::Log, Need::Required));
    let c = signed(Package::plugin("acme/c", "1.0.0").requesting(Capability::Log, Need::Optional));
    for (id, package) in [("acme/a", a), ("acme/b", b), ("acme/c", c)] {
        let _ = instance.site.main(installed(id, &package));
    }
    let (started, told) = instance.start();
    let extensions = started.unwrap().extensions;
    assert_eq!(
        told[3..6],
        [
            "extensions 1 2",
            "extensions/acme/a failed-start",
            "extensions/acme/b capability-not-granted"
        ]
    );
    let left = &extensions.loaded[0];
    assert_eq!(left.id().to_string(), "acme/c");
    assert!(left.access.denied().contains(&Capability::Log));
}

/// specs/023-template-engine FR-014: a theme whose templates do not compile is refused and told of,
/// and the site is served without it; a good theme keeps its templates for as long as it is served.
#[test]
fn a_theme_whose_templates_do_not_compile_is_left_out() {
    let mut instance = Instance::with_publisher();
    let theme = Package::theme("acme/plain", "1.0.0").signed_for_fakes(&signer("acme"));
    let _ = instance.site.main(installed("acme/plain", &theme));
    // Until the site names it, it is only checked (specs/025-theme-runtime US3).
    let (started, told) = instance.start();
    assert_eq!(told[3..5], ["extensions 0 0", "theme  of 0"]);
    assert_eq!(started.unwrap().extensions.installed.len(), 1);
    assert_eq!(instance.sandbox.prepared(), Vec::<Vec<u8>>::new());
    instance.names("acme/plain");
    let started = instance.started();
    let names: Vec<_> = started.extensions.loaded[0]
        .templates
        .iter()
        .flat_map(|templates| instance.templates.names(templates))
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, ["post"]);

    let post = TemplateName::new("post").unwrap();
    instance.templates = FakeTemplates::default().finding(&post, ProblemCode::TemplateSyntax, 1, 9);
    let (started, told) = instance.start();
    let extensions = started.unwrap().extensions;
    assert_eq!(
        told[3..7],
        [
            "extensions 0 1",
            "extensions/acme/plain template-syntax",
            "theme acme/plain of 0",
            "acme/plain Refused"
        ]
    );
    assert_eq!(extensions.refused[0].reason, ProblemCode::TemplateSyntax);
}

/// specs/025-theme-runtime FR-007: content wins over a route of the theme's own, and the start says so.
#[test]
fn a_route_that_content_hides_is_told_of() {
    let mut instance = Instance::with_publisher();
    let routes = ["GET /about/", "GET /free/", "GET fallback"];
    let theme = Package::theme("acme/plain", "1.0.0")
        .routing(&routes, &modules::theme())
        .signed_for_fakes(&signer("acme"));
    let history = crate::history::History::new();
    let about = crate::history::published("", "Us\n");
    let content = history.changes(0, &[("content/pages/about.md", &about)]);
    instance.front_matter = history.front_matter;
    let _ = instance.site.main(content.signed_by(&signer("ana")));
    let _ = instance.site.main(installed("acme/plain", &theme));
    instance.names("acme/plain");
    let (started, told) = instance.start();
    started.unwrap();
    assert_eq!(
        told.last().map(String::as_str),
        Some("acme/plain hidden GET /about/")
    );
}

/// specs/034-navigation-menus FR-031: the site is served all the same, and the start says so once.
#[test]
fn entries_of_menus_that_lead_to_nothing_are_told_of() {
    let instance = Instance::new();
    let menus = "[menus]\nmain = [{front_page = true}, {item = \"pages/gone\"}]\n";
    let settings = "schema = 1\n[site]\ntitle = \"The site\"\nbase_address = \"https://example.com/\"\n\
                    [environments]\nproduction = \"main\"\n";
    let site = document(&format!("{settings}{menus}"));
    instance.site.files.register("title = 1\n", site);
    let (started, told) = instance.start();
    started.unwrap();
    let missing = r#"menus [("menus.main[1].item", "pages/gone")]"#;
    assert_eq!(told.last().map(String::as_str), Some(missing));
    let menus = |one: &&String| one.starts_with("menus");
    assert_eq!(told.iter().filter(menus).count(), 1);
}

/// specs/035-theme-regions-widgets FR-012: the site is served all the same, and the start says so once.
#[test]
fn widgets_that_cannot_be_shown_are_told_of() {
    let instance = Instance::new();
    let widgets = "[regions]\nsidebar = [{ widget = \"search\" }, { widget = \"acme/shop:offers\" }, \
                   { widget = \"html\", html = \"<b\" }]\n";
    let settings = "schema = 1\n[site]\ntitle = \"The site\"\nbase_address = \"https://example.com/\"\n\
                    [environments]\nproduction = \"main\"\n";
    let site = document(&format!("{settings}{widgets}"));
    instance.site.files.register("title = 1\n", site);
    let (started, told) = instance.start();
    started.unwrap();
    let unshown = "regions.sidebar[1].widget what it names is not there, regions.sidebar[2].html its HTML is not \
                   permitted";
    assert_eq!(told.last().map(String::as_str), Some(unshown));
    let widgets = |one: &&String| one.starts_with("regions");
    assert_eq!(told.iter().filter(widgets).count(), 1);
}

/// specs/037-media-references FR-020: the site is served all the same, and the start says so once.
#[test]
fn a_library_that_cannot_be_used_is_told_of() {
    let instance = Instance::new();
    let settings = "schema = 1\n[site]\ntitle = \"The site\"\nbase_address = \"https://example.com/\"\n\
                    [environments]\nproduction = \"main\"\n[library.photos]\nplugin = \"acme/photocloud\"\n";
    instance
        .site
        .files
        .register("title = 1\n", document(settings));
    let (started, told) = instance.start();
    started.unwrap();
    let library: Vec<_> = { told.iter() }
        .filter(|one| one.starts_with("library"))
        .collect();
    assert_eq!(library, ["library photos 0: the plugin is not installed"]);
}
