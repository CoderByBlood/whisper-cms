//! Contract tests of starting a server (specs/018-server-runtime research R4, FR-001 to FR-006,
//! FR-009).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;

use application::configuration::{Node, Position, ProblemCode, SourceFile, Value};
use application::content::Formats;
use application::extensions::{Invocation, LoadedExtensions};
use application::index::{ContentIndex, IndexError, IndexStore as _, RebuildError};
use application::live::{Failure, Step};
use application::repository::GitError;
use application::repository::SiteRepository;
use application::serving::{
    Branches, FormerSite, IndexUse, Next, Served, StartError, StartPorts, StartStep, StartWarning,
    Started, ToServe, dropped, former_site, may_return, next_to_serve, start, start_at,
};
use application::templates::TemplateEngine;
use domain::configuration::{
    BranchName, EnvironmentName, InstanceSettings, RepositorySource, ServerSettings, SiteDirectory,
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
use crate::signed::{IDENTITIES, Site, by, clone_path, key as signer, source};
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
        self.names_with(theme, "");
    }

    /// The same with `more` at the end of its settings.
    fn names_with(&self, theme: &str, more: &str) {
        let mut entries = site_toml("Committed").root;
        if let Value::Table(entries) = &mut entries.value
            && let Some((_, site)) = entries.iter_mut().find(|(key, _)| key.name == "site")
            && let Value::Table(site) = &mut site.value
        {
            site.push(entry(5, "theme", text(theme)));
        }
        if let Value::Table(entries) = &mut entries.value
            && let Value::Table(more) = document(more).value
        {
            entries.extend(more);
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

    /// Does the steps of a start on `commit`, with the index in `store`, beside `first`.
    fn start_at(
        &self,
        first: &Ready,
        commit: &CommitId,
        store: &FakeIndexStore,
    ) -> (Outcome, Vec<String>) {
        let mut told = Vec::new();
        let clone = self.site.fakes.repository(&clone_path());
        let served = ToServe {
            environment: EnvironmentName::new("production").unwrap(),
            branch: self.site.names.main.clone(),
            commit: commit.clone(),
        };
        let environments = first.site.environments();
        let of = (
            &clone,
            environments,
            Some(&self.site.trusted),
            Branches::Followed,
        );
        let started = start_at(&ports!(self, store), of, served, |step| {
            told.push(shown(&step));
        });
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

/// The index of an earlier commit is brought to the present one unless a setting differs that shapes it
/// (specs/040-blue-green-swaps research R4).
#[test]
fn an_index_is_updated_when_that_gives_the_same_as_building_it() {
    let mut instance = Instance::new();
    let word = |word: &str| word.to_owned();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let first = posts(&instance, &names, "1\n");
    assert_eq!(used(&mut instance), (first, word("Built")));
    let second = posts(&instance, &["c"], "2\n");
    assert_eq!(used(&mut instance), (second, word("Updated")));
    let nothing = instance.site.main(by("ana", "README.md", "another"));
    assert_eq!(used(&mut instance), (nothing, word("Updated")));
    // Content and configuration in one commit: the title shapes nothing.
    let commit = by("ana", "site.toml", "second");
    let commit = written(&instance.front_matter, commit, "d", &post("d", "2\n"));
    let configured = instance.site.main(commit);
    assert_eq!(used(&mut instance), (configured, word("Updated")));
    // So much that an update would not be faster.
    let many = posts(&instance, &names, "3\n");
    assert_eq!(used(&mut instance), (many, word("Built")));
    // Another right of somebody shapes nothing, and another who may be an author does.
    for (people, index) in [("bo rests", "Updated"), ("with cy", "Built")] {
        let commit = instance.site.main(by("ana", IDENTITIES, people));
        assert_eq!(used(&mut instance), (commit, word(index)));
    }
    // The commit of the index is gone.
    let mut other = Instance::new();
    other.store = instance.store.clone();
    let (started, told) = other.start();
    assert!(started.is_ok() && told[5].ends_with("Built"), "{told:?}");
}

/// A second instance beside one that is served: what it gives and tells is what a start on that commit does, and the index
/// of the first stays as it is (specs/040-blue-green-swaps FR-006, FR-010).
#[test]
fn an_instance_of_a_given_commit_is_that_of_a_start_on_it() {
    let instance = Instance::new();
    let first = instance.started();
    let before = first.index.build().clone();
    let commit = by("ana", "site.toml", "second");
    let commit = written(&instance.front_matter, commit, "a", &post("a", "1\n"));
    let commit = instance.site.main(commit);
    instance.pull();
    // Whether its index begins empty, or as a copy of the present one.
    let copy = FakeIndexStore::default();
    let _ = instance.start_at(&first, &before.commit, &copy).0.unwrap();
    for store in [&FakeIndexStore::default(), &copy] {
        let (made, told) = instance.start_at(&first, &commit, store);
        let made = made.unwrap();
        assert_eq!(made.site.title().as_str(), "Second");
        assert_eq!(instance.store.open().unwrap().build(), &before);
        let other = Instance {
            store: FakeIndexStore::default(),
            ..Instance::new()
        };
        assert_eq!(other.store.commits(), 0);
        let mut again = instance.start_at(&first, &commit, &other.store);
        assert_eq!(again.0.unwrap().state, made.state);
        // Only how the index came to be may differ.
        assert_eq!(
            (again.1.pop().is_some(), told.len()),
            (true, again.1.len() + 1)
        );
        assert_eq!(again.1, told[..again.1.len()]);
    }
    let (restarted, told) = instance.start();
    let (made, same) = instance.start_at(&first, &commit, &instance.store);
    let (restarted, made) = (restarted.unwrap(), made.unwrap());
    assert_eq!(restarted.state, made.state);
    assert_eq!(told[..5], same[..5]);
    // A commit that is not there.
    let gone = CommitId::from_bytes([9; 20]);
    let error = instance.start_at(&first, &gone, &copy).0.unwrap_err();
    assert!(matches!(error, StartError::Configuration(_)), "{error:?}");
}

/// Which reasons lie in the commit, so that only another one helps, and which can pass
/// (specs/040-blue-green-swaps research R9).
#[test]
fn a_reason_lies_in_the_commit_or_can_pass() {
    let invalid = |code| {
        let instance = Instance::of(Site::with_people("not a document"));
        let StartError::Policy(mut invalid) = instance.error() else {
            panic!("the policy is valid");
        };
        let mut problem = invalid.files.remove(0).1.iter().next().unwrap().clone();
        problem.code = code;
        application::configuration::Invalid::one(problem)
    };
    let path = || "content/a.md".to_owned();
    let environment = || EnvironmentName::new("production").unwrap();
    let io = GitError::Unreachable {
        address: "here".to_owned(),
        reason: "away".to_owned(),
    };
    let in_commit = [
        StartError::EnvironmentRequired { defined: vec![] },
        StartError::Git(GitError::UnknownEnvironment {
            environment: path(),
            defined: vec![],
        }),
        StartError::Configuration(invalid(ProblemCode::MissingSetting)),
        StartError::Policy(invalid(ProblemCode::MissingSetting)),
        StartError::Index(RebuildError::Invalid(invalid(ProblemCode::UnknownAuthor))),
        StartError::Index(RebuildError::Git(GitError::TooLarge {
            path: path(),
            environment: environment(),
            size: 9,
            limit: 1,
        })),
    ];
    let passing = [
        StartError::Git(io.clone()),
        StartError::Configuration(invalid(ProblemCode::Unreadable)),
        StartError::Policy(invalid(ProblemCode::Unreadable)),
        StartError::Index(RebuildError::Invalid(invalid(ProblemCode::Unreadable))),
        StartError::Index(RebuildError::Git(io)),
        StartError::Index(RebuildError::Index(IndexError::InUse)),
        StartError::Damaged(domain::repository::IntegrityReport {
            heads: vec![],
            checked_out: None,
            problems: vec![],
        }),
    ];
    for (errors, passes) in [(&in_commit[..], false), (&passing, true)] {
        for error in errors {
            assert_eq!(error.is_passing(), passes, "{error:?}");
            let failure = Failure::of(Step::Content, error.clone());
            assert_eq!(
                (failure.passing, failure.reason),
                (passes, error.to_string())
            );
            assert_eq!(
                failure.problems.is_some(),
                format!("{error:?}").contains("Invalid {")
            );
        }
    }
}

/// The items of somebody who is no author any more are not valid, though their files are as before.
#[test]
fn a_removed_author_makes_their_items_invalid() {
    let instance = Instance::new();
    let text = post("a", "1\n").replace("\"ana\"", "\"bo\"");
    let first = by("ana", "README.md", "1");
    let first = written(&instance.front_matter, first, "a", &text);
    let _ = instance.site.main(first);
    let _ = instance.started();
    let _ = instance.site.main(by("ana", IDENTITIES, "without bo"));
    instance.pull();
    let error = instance.error();
    let StartError::Index(RebuildError::Invalid(invalid)) = &error else {
        panic!("{error:?}");
    };
    let [(file, problems)] = &invalid.files[..] else {
        panic!("{invalid:?}");
    };
    assert!(file.ends_with("a.md"), "{file:?}");
    let codes: Vec<_> = problems.iter().map(|problem| problem.code).collect();
    assert_eq!(codes, [ProblemCode::UnknownAuthor]);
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

/// Somebody moves the branch when its commits are verified already: the integrity check finds the one that is not, and
/// the next start goes back to what was verified.
#[test]
fn a_commit_that_comes_while_others_are_verified_is_not_served() {
    let instance = Instance::new();
    let verified = instance.site.main(by("ana", "media/a.txt", "a"));
    let _ = instance.started();
    let late = instance.site.main(by("mallory", "media/a.txt", "b"));
    let clone = instance.site.fakes.repository(&clone_path());
    clone.move_before("checked_out", &instance.site.names.main, &late);
    assert!(matches!(instance.error(), StartError::Damaged(_)));
    assert_eq!(instance.started().state.commit, verified);
}

/// While a server makes an instance of a commit, the next one can come. Its next look verifies that one, and nothing is wrong
/// with the instance. Something that is missing from the repository still is.
#[test]
fn a_commit_that_comes_while_an_instance_is_made_is_no_damage() {
    let instance = Instance::new();
    let verified = instance.site.main(by("ana", "media/a.txt", "a"));
    let first = instance.started();
    let late = instance.site.main(by("mallory", "media/a.txt", "b"));
    let clone = instance.site.fakes.repository(&clone_path());
    clone.move_before("verify", &instance.site.names.main, &late);
    let store = FakeIndexStore::default();
    let made = instance.start_at(&first, &verified, &store).0;
    assert_eq!(made.unwrap().state.commit, verified);
    let head = SiteRepository::head(&clone, &instance.site.names.main);
    assert_eq!(head, Ok(Some(late)));
    clone.lose(&verified);
    let error = instance.start_at(&first, &verified, &store).0.unwrap_err();
    assert!(matches!(error, StartError::Damaged(_)), "{error:?}");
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

/// An index that an older or a newer WhisperCMS made is built again once, and why is said
/// (specs/089-page-feed-repairs FR-018).
#[test]
fn an_index_of_another_program_is_renewed_once() {
    let built = Instance::new();
    let index = built.started().index.build().clone();
    let used = |told: &[String], used: IndexUse| told[5].ends_with(&format!("{used:?}"));
    let of = |program: &str| application::index::IndexBuild {
        program: program.to_owned(),
        ..index.clone()
    };
    let stale = |schema_version: u32| application::index::IndexBuild {
        schema_version,
        ..index.clone()
    };
    for other in [
        of("0.0.1"),
        of("99.0.0"),
        stale(index.schema_version - 1),
        stale(index.schema_version + 1),
    ] {
        let mut instance = Instance::new();
        instance.store = FakeIndexStore::default().with_index(other, &[]);
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().state, built.started().state);
        assert!(used(&told, IndexUse::Renewed), "{told:?}");
        let (started, told) = instance.start();
        assert_eq!(started.unwrap().index.build(), &index);
        assert!(used(&told, IndexUse::Reused), "{told:?}");
        assert_eq!(instance.store.commits(), 1);
    }
}

/// A start that ends before the index is built leaves the other one, and the next start builds it.
#[test]
fn an_index_that_was_not_renewed_yet_is_renewed_by_the_next_start() {
    let mut instance = Instance::new();
    let index = instance.started().index.build().clone();
    let other = application::index::IndexBuild {
        program: "0.0.1".to_owned(),
        ..index
    };
    instance.store = FakeIndexStore::default().with_index(other.clone(), &[]);
    let file = "content/posts/a.md";
    let _ = instance.site.main(by("ana", file, "---\nx\n---\n"));
    instance.pull();
    assert!(matches!(
        instance.error(),
        StartError::Index(RebuildError::Invalid(_))
    ));
    assert_eq!(instance.store.open().unwrap().build(), &other);
    // The same site without the mistake.
    let mut mended = Instance::new();
    mended.store = instance.store;
    let (started, told) = mended.start();
    assert!(started.is_ok());
    assert!(
        told[5].ends_with(&format!("{:?}", IndexUse::Renewed)),
        "{told:?}"
    );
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

/// As above, for an address that a redirect or a file for search engines has.
#[test]
fn a_route_that_a_setting_hides_is_told_of() {
    let instance = Instance::with_publisher();
    let routes = [
        "GET /old/",
        "GET /robots.txt/",
        "GET /free/",
        "GET fallback",
    ];
    let theme = Package::theme("acme/plain", "1.0.0")
        .routing(&routes, &modules::theme())
        .signed_for_fakes(&signer("acme"));
    let _ = instance.site.main(installed("acme/plain", &theme));
    let redirect = "[[redirects]]\nfrom = \"/old/\"\nto = \"/\"\n";
    instance.names_with("acme/plain", redirect);
    let (started, told) = instance.start();
    started.unwrap();
    assert_eq!(
        told.last().map(String::as_str),
        Some("acme/plain hidden GET /old/, GET /robots.txt/")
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

/// What a server of `production`, now in the branch `main`, serves after the commit `after`.
fn next(instance: &Instance, after: &CommitId) -> Result<Next, Box<StartError>> {
    let clone = instance.site.fakes.repository(&clone_path());
    let production = EnvironmentName::new("production").unwrap();
    let present = (&production, Some(&instance.site.names.main));
    let trusted = &instance.site.trusted;
    next_to_serve(
        &ports!(instance, &instance.store),
        &clone,
        present,
        after,
        trusted,
    )
    .map_err(Box::new)
}

/// The `site.toml` whose environments are `entries`.
fn environments(entries: &[(&str, &str)]) -> Node {
    let mut site = site_entries();
    let all = entries
        .iter()
        .map(|(name, branch)| entry(7, name, text(branch)));
    replace(
        &mut site,
        "environments",
        entry(6, "environments", table(all.collect())),
    );
    crate::support::file("site.toml", site).root
}

/// Another branch for the environment is served only if it exists, is verified, and says so itself: otherwise a server
/// would go to and fro (specs/040-blue-green-swaps, edge cases).
#[test]
fn a_commit_can_lead_to_another_branch() {
    let mut instance = Instance::new();
    let files = std::mem::take(&mut instance.site.files);
    instance.site.files = files
        .with_document("moved", environments(&[("production", "staging")]))
        .with_document("absent", environments(&[("production", "nowhere")]))
        .with_document("dropped", environments(&[("staging", "staging")]))
        .with_document("invalid", table_of_nothing());
    let _ = instance.started();
    let same = instance.site.main(by("ana", "media/a.txt", "a"));
    instance.pull();
    let (served, environments, warning) = next(&instance, &same).unwrap();
    assert_eq!(
        (served.commit, served.branch),
        (same, instance.site.names.main.clone())
    );
    assert!(environments.branch("production").is_some() && warning.is_none());

    for (text, kind) in [
        ("absent", "missing_branch"),
        ("dropped", "unknown_environment"),
        ("invalid", "invalid"),
    ] {
        let commit = instance.site.main(by("ana", "site.toml", text));
        instance.pull();
        assert_eq!(next(&instance, &commit).unwrap_err().kind(), kind, "{text}");
    }

    // The branch says that the environment has the former one.
    let moved = instance.site.main(by("ana", "site.toml", "moved"));
    let _ = instance.site.staging(by("ana", "site.toml", "title = 1\n"));
    instance.pull();
    let error = next(&instance, &moved).unwrap_err();
    assert_eq!(error.kind(), "branches_disagree");
    assert!(!error.is_passing());
    assert!(error.to_string().contains("`staging`") && error.to_string().contains("`main`"));

    let head = instance.site.staging(by("ana", "site.toml", "moved"));
    instance.pull();
    let (served, _, warning) = next(&instance, &moved).unwrap();
    assert_eq!(
        (&served.commit, &served.branch),
        (&head, &instance.site.names.staging)
    );
    assert_eq!(warning, None);
    // What nobody may add there is not served, and the operator is told.
    let _ = instance.site.staging(by("mallory", "media/c.txt", "c"));
    let clone = instance.site.fakes.repository(&clone_path());
    let _ = instance.site.pull(&clone);
    let (served, _, _) = next(&instance, &moved).unwrap();
    assert_eq!(served.commit, head);
}

/// That `ask` fails whichever of its calls of the repository does.
fn ends_with_each_failure<T: std::fmt::Debug>(
    instance: &Instance,
    ask: impl Fn() -> Result<T, Box<StartError>>,
) {
    let called = instance.site.fakes.calls().len();
    assert!(ask().is_ok());
    let calls = instance.site.fakes.calls().split_off(called);
    assert_ne!(calls, [] as [&str; 0]);
    for (index, operation) in calls.iter().enumerate() {
        let broken = GitError::Io {
            path: PathBuf::from("broken"),
            reason: "broken".to_owned(),
        };
        instance.site.fakes.fail_after(index, broken);
        let asked = ask();
        // Nothing is served from the working copy, so it keeps nothing back.
        let is_beside = *operation == "update_working_copy";
        assert!(
            asked.is_err() || is_beside,
            "{index} {operation}: {asked:?}"
        );
    }
}

/// No failure of the repository is lost while a server looks for what it serves next, or may go back to.
#[test]
fn every_failure_of_the_repository_ends_looking_for_a_commit() {
    let mut instance = Instance::new();
    let files = std::mem::take(&mut instance.site.files);
    let elsewhere = environments(&[("production", "staging")]);
    instance.site.files = files.with_document("moved", elsewhere);
    let _ = instance.started();
    let first = instance.site.main(by("ana", "media/a.txt", "1"));
    let _ = instance.site.main(by("ana", "media/a.txt", "2"));
    instance.pull();
    ends_with_each_failure(&instance, || again(&instance, ("production", &first), None));
    let head = instance.site.staging(by("ana", "site.toml", "moved"));
    let moved = instance.site.main(by("ana", "site.toml", "moved"));
    instance.pull();
    ends_with_each_failure(&instance, || next(&instance, &moved));

    // Somebody moves the branch by hand to what nobody may add: the one before it is served, and the operator is told.
    let late = instance.site.staging(by("mallory", "media/c.txt", "c"));
    let clone = instance.site.fakes.repository(&clone_path());
    clone.move_before("head", &instance.site.names.staging, &late);
    let (served, _, warning) = next(&instance, &moved).unwrap();
    assert_eq!(served.commit, head);
    assert!(
        matches!(warning, Some(StartWarning::Refused(_))),
        "{warning:?}"
    );
}

/// A document without anything.
fn table_of_nothing() -> Node {
    Node {
        position: Position::new(1, 1),
        value: table(vec![]),
    }
}

/// An extension that was refused before stays so, and one that is refused now is found. A file that belongs to none is no
/// extension (specs/040-blue-green-swaps FR-028).
#[test]
fn only_an_extension_that_is_newly_refused_is_found() {
    let instance = Instance::with_publisher();
    let none = instance.started().extensions;
    let _ = instance.site.main(gallery("1.0.0", "acme"));
    let good = instance.pulled().extensions;
    let _ = instance
        .site
        .main(by("ana", "extensions/acme/note.txt", "x"));
    let stray = instance.pulled().extensions;
    assert!(good.refused.is_empty() && stray.refused.len() == 1);
    let _ = instance.site.main(gallery("1.0.1", "bo"));
    let ready = instance.pulled();
    let (bad, policy) = (ready.extensions, ready.policy.set);
    assert_eq!(bad.refused.len(), 2);
    let places = |old, new| -> Vec<String> {
        let found = dropped(old, (new, &policy));
        assert!(found.withdrawn.is_empty(), "{found:?}");
        { found.failed.iter() }
            .map(|one| one.place.clone())
            .collect()
    };
    assert_eq!(places(&none, &good), [""; 0]);
    assert_eq!(places(&good, &stray), [""; 0]);
    for old in [&none, &good, &stray] {
        assert_eq!(places(old, &bad), ["extensions/acme/gallery"]);
    }
    assert_eq!(places(&bad, &bad), [""; 0]);
}

/// Whether `commit`, which was served last in `environment`, may be served again by a server of the environment `named`:
/// it and the newest one.
fn again(
    instance: &Instance,
    (environment, commit): (&str, &CommitId),
    named: Option<&str>,
) -> Result<Option<(CommitId, CommitId)>, Box<StartError>> {
    let clone = instance.site.fakes.repository(&clone_path());
    let name = |name| EnvironmentName::new(name).unwrap();
    let noted = Served {
        environment: name(environment),
        commit: commit.clone(),
    };
    let trusted = &instance.site.trusted;
    let ports = &ports!(instance, &instance.store);
    let found = may_return(ports, &clone, &noted, named.map(name).as_ref(), trusted);
    let found = found.map_err(Box::new)?;
    Ok(found.map(|earlier| {
        assert_eq!(earlier.served.environment, noted.environment);
        assert_eq!(
            earlier.environments.branch(environment),
            Some(&earlier.served.branch)
        );
        (earlier.served.commit, earlier.newest)
    }))
}

/// Only what lies in the verified history of the branch may be served again (specs/040-blue-green-swaps FR-027, research
/// R13).
#[test]
fn only_a_state_that_the_branch_had_may_be_served_again() {
    let instance = Instance::new();
    let start = instance.started().state.commit;
    assert_eq!(start, instance.site.trusted);
    let first = instance.site.main(by("ana", "media/a.txt", "1"));
    let newest = instance.site.main(by("ana", "site.toml", "nothing"));
    instance.pull();
    for earlier in [&start, &first] {
        for named in [None, Some("production")] {
            let expected = Some((earlier.clone(), newest.clone()));
            assert_eq!(
                again(&instance, ("production", earlier), named),
                Ok(expected)
            );
        }
    }
    let none = |found| assert_eq!(found, Ok(None));
    // It is the newest one, which is not valid either.
    let error = again(&instance, ("production", &newest), None).unwrap_err();
    assert_eq!(error.kind(), "invalid");
    // Another environment is served now, or is asked for.
    none(again(&instance, ("production", &first), Some("staging")));
    // Nobody has it.
    let gone = CommitId::from_bytes([9; 20]);
    none(again(&instance, ("production", &gone), None));
    let error = again(&instance, ("elsewhere", &first), None).unwrap_err();
    assert_eq!(error.kind(), "unknown_environment");

    // The newest one that may be served is the one before a commit that is refused.
    let _ = instance.site.main(by("mallory", "media/a.txt", "2"));
    let clone = instance.site.fakes.repository(&clone_path());
    let _ = instance.site.pull(&clone);
    let expected = Some((first.clone(), newest));
    assert_eq!(again(&instance, ("production", &first), None), Ok(expected));
}

/// The newest one is not served again.
#[test]
fn the_newest_commit_is_no_earlier_one() {
    let instance = Instance::new();
    let _ = instance.started();
    let newest = instance.site.main(by("ana", "media/a.txt", "1"));
    instance.pull();
    assert_eq!(again(&instance, ("production", &newest), None), Ok(None));
    // What was merged was never a state of the branch.
    let side = instance.site.staging(by("ana", "media/b.txt", "1"));
    let merge = by("ana", "media/c.txt", "1").merging(&side);
    let _ = instance.site.main(merge);
    instance.pull();
    assert_eq!(again(&instance, ("production", &side), None), Ok(None));
    assert!(
        again(&instance, ("production", &newest), None)
            .unwrap()
            .is_some()
    );
}

/// Whether a start serves an earlier commit instead lies in the reason.
#[test]
fn only_a_reason_in_the_commit_leaves_the_earlier_one() {
    let environment = EnvironmentName::new("production").unwrap();
    let branch = BranchName::new("nowhere").unwrap();
    let missing = StartError::Git(GitError::MissingBranch {
        environment,
        branch,
    });
    assert!(missing.is_passing() && missing.leaves_the_earlier());
    let in_commit = StartError::EnvironmentRequired { defined: vec![] };
    assert!(!in_commit.is_passing() && in_commit.leaves_the_earlier());
    let passing = StartError::Index(RebuildError::Index(IndexError::InUse));
    assert!(passing.is_passing() && !passing.leaves_the_earlier());
}
