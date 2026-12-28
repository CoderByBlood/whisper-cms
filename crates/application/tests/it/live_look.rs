//! Looking for something new in the repository of a running server, and taking it up
//! (specs/039-live-content-updates research R8, R9; every arrow of the diagram *A look* in data-model.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::{Formats, SiteRules, split};
use application::index::{
    CommitContent, IndexStore, RebuildError, Updated, index_commit, snapshot,
};
use application::live::{Looks, Report, Waiting, Watched, Why};
use application::policy::load_policy_at;
use application::repository::{BranchMove, Fetched, GitError, SiteRepository, fetch};
use domain::configuration::{EnvironmentName, SiteConfiguration};
use domain::policy::PolicySet;
use domain::repository::{CommitId, VerifiedRecord};
use jiff::Timestamp;
use testkit::fakes::{
    FakeCommit, FakeCredentials, FakeFrontMatter, FakeIndex, FakeIndexStore, FakeMarkup,
    FakeRepository,
};

use crate::history::{SITE, document, post, settings};
use crate::signed::{IDENTITIES, Site, by, key, source};

/// A server of the signed site, and where its commits come from.
struct Server {
    site: Site,
    clone: FakeRepository,
    front_matter: FakeFrontMatter,
    store: FakeIndexStore,
    settings: SiteConfiguration,
    policy: PolicySet,
    started: CommitId,
    served: FakeIndex,
    environment: EnvironmentName,
    looks: Looks,
    minute: i64,
}

impl Server {
    /// Started with a post `one` on `main`.
    fn new() -> Self {
        let mut site = Site::new();
        site.files = site
            .files
            .with_document("title = 1\n", document(SITE).unwrap());
        let front_matter = FakeFrontMatter::default();
        // So many that a few changed ones do not have all built again.
        let first = by("ana", "README.md", "");
        let posts = ["one", "a", "b", "c", "d", "e"];
        let first = posts.into_iter().fold(first, |commit, name| {
            written(&front_matter, commit, name, &post(name, "1\n"))
        });
        let started = site.main(first);
        let clone = site.cloned();
        let _ = site.pull(&clone).unwrap();
        let policy = load_policy_at(&clone, &site.files, &site.engine, &started);
        let policy = policy.unwrap().unwrap().set;
        let store = FakeIndexStore::default();
        let settings = settings(SITE);
        let _ = index_commit(
            &CommitContent::new(&clone, started.clone()),
            &site.files,
            Formats {
                front_matter: &front_matter,
                markup: &FakeMarkup,
            },
            &store,
            &site.metrics,
            SiteRules::of(&settings),
            Some(&policy),
        )
        .unwrap();
        let served = store.open().unwrap();
        let mut all = Self {
            site,
            clone,
            front_matter,
            store,
            settings,
            policy,
            started,
            served,
            environment: EnvironmentName::new("production").unwrap(),
            looks: Looks::default(),
            minute: 0,
        };
        // The first look has nothing to compare with.
        assert_eq!(all.look(None).unwrap(), None);
        all
    }

    /// The commit that changes the post `name` to `text`, by `ana`.
    fn post(&self, name: &str, text: &str) -> FakeCommit {
        written(&self.front_matter, FakeCommit::default(), name, text).signed_by(&key("ana"))
    }

    /// One look a minute after the last; what it took up is served from then on.
    fn look(&mut self, fetched: Option<&Fetched>) -> Result<Option<Updated>, RebuildError> {
        self.minute += 1;
        let now = Timestamp::from_second(self.minute * 60).unwrap();
        let watched = Watched {
            verification: self
                .site
                .verification(&self.site.trusted, &self.site.metrics),
            formats: Formats {
                front_matter: &self.front_matter,
                markup: &FakeMarkup,
            },
            store: &self.store,
            environments: &self.site.names.environments,
            environment: &self.environment,
            started: &self.started,
            rules: SiteRules::of(&self.settings),
            policy: &self.policy,
        };
        let look = self
            .looks
            .look(&self.clone, &watched, &self.served, (fetched, now))?;
        if let Some(updated) = &look {
            self.served = self.store.open().unwrap();
            assert_eq!(
                &updated.build,
                application::index::ContentIndex::build(&self.served)
            );
        }
        Ok(look)
    }

    /// What the remote has, fetched but not looked at.
    fn fetch(&self) -> Fetched {
        let credentials = FakeCredentials::default();
        let environments = &self.site.names.environments;
        fetch(&self.clone, Some(&source()), environments, &credentials).unwrap()
    }

    /// Moves `main` of the server's repository to `commit`, as `git pull` and `git commit` do.
    fn by_hand(&self, commit: &CommitId) {
        let _ = self.fetch();
        let main = self.site.names.main.clone();
        let from = self.clone.head(&main).unwrap();
        let to = commit.clone();
        self.clone
            .move_branches(&[BranchMove {
                branch: main,
                from,
                to,
            }])
            .unwrap();
    }

    fn head(&self) -> CommitId {
        self.clone.head(&self.site.names.main).unwrap().unwrap()
    }

    fn commit(&self) -> CommitId {
        application::index::ContentIndex::build(&self.served)
            .commit
            .clone()
    }

    /// The reason that something waits, its commit, and the minute of the first look that found it.
    fn waiting(&self) -> Option<(&'static str, CommitId, i64)> {
        let shown = |waiting: &Waiting| {
            (
                waiting.why.kind(),
                waiting.commit.clone(),
                waiting.since.as_second() / 60,
            )
        };
        self.looks.waiting().map(shown)
    }
}

/// `commit` with the post `name` changed to `text`.
pub fn written(
    front_matter: &FakeFrontMatter,
    commit: FakeCommit,
    name: &str,
    text: &str,
) -> FakeCommit {
    if let Ok(parts) = split(text.as_bytes())
        && let Some(root) = document(parts.front_matter)
    {
        front_matter.register(parts.format, parts.front_matter, root);
    }
    commit.file(&format!("content/posts/{name}.md"), text)
}

/// How many items `look` changed; `None` if it took nothing up.
fn changed(look: Option<&Updated>) -> Option<usize> {
    look.map(|updated| updated.changed.len())
}

#[test]
fn nothing_but_the_branches_is_read_when_none_moved() {
    let mut server = Server::new();
    server.site.fakes.forget_calls();
    assert_eq!(server.look(None).unwrap(), None);
    assert_eq!(server.site.fakes.calls(), ["head", "head"]);
    assert_eq!(server.waiting(), None);
}

#[test]
fn a_commit_is_taken_up_however_it_came() {
    let mut server = Server::new();
    // With a fetch, and nobody but `ana` knows the site has more than one post.
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    let fetched = server.fetch();
    let look = server.look(Some(&fetched)).unwrap();
    assert_eq!(
        (changed(look.as_ref()), server.commit(), server.head()),
        (Some(1), two.clone(), two)
    );
    // By hand, several at once, of which the last says what is served.
    let _ = server.site.main(server.post("two", &post("two", "Two\n")));
    let last = server
        .site
        .main(server.post("three", &post("three", "3\n")));
    server.by_hand(&last);
    let look = server.look(None).unwrap();
    assert_eq!((changed(look.as_ref()), server.commit()), (Some(2), last));
    // One that changes neither content nor configuration.
    let readme = server.site.main(by("ana", "README.md", "Read me."));
    server.by_hand(&readme);
    let look = server.look(None).unwrap();
    assert_eq!((changed(look.as_ref()), server.commit()), (Some(0), readme));
    assert_eq!(server.look(None).unwrap(), None);
    assert_eq!(server.waiting(), None);
    // What the store has is what a rebuild gives.
    let there = snapshot(&server.served);
    server.store = FakeIndexStore::default();
    let commit = server.commit();
    let _ = index_commit(
        &CommitContent::new(&server.clone, commit),
        &server.site.files,
        Formats {
            front_matter: &server.front_matter,
            markup: &FakeMarkup,
        },
        &server.store,
        &server.site.metrics,
        SiteRules::of(&server.settings),
        Some(&server.policy),
    )
    .unwrap();
    assert_eq!(snapshot(&server.store.open().unwrap()), there);
}

#[test]
fn a_fetch_that_brought_nothing_changes_nothing() {
    let mut server = Server::new();
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!(server.waiting(), None);
}

#[test]
fn another_configuration_waits_until_it_is_taken_back() {
    for (path, text, former, part) in [
        ("site.toml", "roles", Some("title = 1\n"), "site.toml"),
        (IDENTITIES, "with cy", Some("people"), "policy"),
        (
            "extensions/acme/gallery/extension.toml",
            "?",
            None,
            "extensions",
        ),
        ("settings/acme.gallery.toml", "?", None, "settings"),
    ] {
        let mut server = Server::new();
        let before = server.commit();
        let commit = server.post("two", &post("two", "2\n")).file(path, text);
        let commit = server.site.main(commit);
        server.by_hand(&commit);
        assert_eq!(server.look(None).unwrap(), None);
        assert_eq!(
            server.waiting(),
            Some(("configuration", commit, 2)),
            "{path}"
        );
        let why = server.looks.waiting().map(|waiting| &waiting.why);
        assert_eq!(why, Some(&Why::Configuration(vec![part])));
        assert_eq!(server.commit(), before);
        // Content alone does not help, and it waits with the newest commit.
        let more = server
            .site
            .main(server.post("three", &post("three", "3\n")));
        server.by_hand(&more);
        assert_eq!(changed_after(&mut server), None);
        assert_eq!(server.waiting(), Some(("configuration", more, 3)));
        let back = FakeCommit::default().signed_by(&key("ana"));
        let back = match former {
            Some(former) => back.file(path, former),
            None => back.without(path),
        };
        let back = server.site.main(back);
        server.by_hand(&back);
        assert_eq!(changed_after(&mut server), Some(2));
        assert_eq!((server.commit(), server.waiting()), (back, None));
    }
}

/// What a look without a fetch changed.
fn changed_after(server: &mut Server) -> Option<usize> {
    changed(server.look(None).unwrap().as_ref())
}

#[test]
fn invalid_content_waits_until_it_is_repaired() {
    let mut server = Server::new();
    let before = server.commit();
    let _ = server.site.main(server.post("two", &post("two", "2\n")));
    // Another post has the address already.
    let invalid = server.site.main(server.post("three", &post("one", "3\n")));
    server.by_hand(&invalid);
    // The valid one before it is not shown either.
    assert_eq!(changed_after(&mut server), None);
    assert_eq!(server.waiting(), Some(("invalid", invalid.clone(), 2)));
    assert_eq!((server.commit(), server.store.commits()), (before, 1));
    // Nothing moved, and it still waits; also when a fetch finds the same again.
    assert_eq!(changed_after(&mut server), None);
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!(server.waiting(), Some(("invalid", invalid, 2)));
    let repaired = server
        .site
        .main(server.post("three", &post("three", "3\n")));
    server.by_hand(&repaired);
    assert_eq!(changed_after(&mut server), Some(2));
    assert_eq!((server.commit(), server.waiting()), (repaired, None));
}

#[test]
fn a_refused_commit_goes_back_and_the_verified_ones_before_it_count() {
    let mut server = Server::new();
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    let unsigned = written(
        &server.front_matter,
        FakeCommit::default(),
        "three",
        &post("three", "3\n"),
    );
    let refused = server.site.main(unsigned);
    server.by_hand(&refused);
    assert_eq!(changed_after(&mut server), Some(1));
    assert_eq!((server.commit(), server.head()), (two.clone(), two.clone()));
    assert_eq!(server.waiting(), Some(("refused", refused.clone(), 2)));
    // Nothing moves until something else comes.
    assert_eq!(server.look(None).unwrap(), None);
    assert_eq!(server.waiting(), Some(("refused", refused.clone(), 2)));
    // The remote still has it.
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!(
        (server.head(), server.waiting().unwrap().0),
        (two, "refused")
    );
}

#[test]
fn a_rewritten_history_of_the_remote_is_not_followed() {
    let mut server = Server::new();
    let before = server.commit();
    let trusted = server.site.trusted.clone();
    let commit = server
        .post("one", &post("one", "Another\n"))
        .from(Some(&trusted));
    let rewritten = server.site.main(commit);
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!((server.commit(), server.head()), (before.clone(), before));
    assert_eq!(server.waiting(), Some(("refused", rewritten, 2)));
}

/// Somebody gave the branch the history of another environment by hand, which is verified. A start would serve it.
#[test]
fn a_history_that_was_rewritten_by_hand_waits_for_a_restart() {
    let mut server = Server::new();
    let trusted = server.site.trusted.clone();
    let before = server.commit();
    let other = { server.post("two", &post("two", "2\n")) }.from(Some(&trusted));
    let other = server.site.staging(other);
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!(server.waiting(), None);
    server.by_hand(&other);
    assert_eq!(changed_after(&mut server), None);
    assert_eq!((server.commit(), server.head()), (before, other.clone()));
    assert_eq!(server.waiting(), Some(("rewritten", other, 3)));
}

#[test]
fn an_earlier_commit_is_never_served() {
    let mut server = Server::new();
    let (first, two) = (
        server.commit(),
        server.site.main(server.post("two", &post("two", "2\n"))),
    );
    server.by_hand(&two);
    assert_eq!(changed_after(&mut server), Some(1));
    server.by_hand(&first);
    assert_eq!(changed_after(&mut server), None);
    assert_eq!(
        (server.commit(), server.waiting()),
        (two.clone(), Some(("behind", first, 3)))
    );
    server.by_hand(&two);
    assert_eq!((changed_after(&mut server), server.waiting()), (None, None));
}

#[test]
fn a_branch_that_is_gone_is_told_and_changes_nothing() {
    let mut server = Server::new();
    let before = server.commit();
    server.site.remote().remove(&server.site.names.main);
    let fetched = server.fetch();
    assert_eq!(server.look(Some(&fetched)).unwrap(), None);
    assert_eq!(server.waiting(), Some(("missing", before.clone(), 2)));
    // The same with the branch of the server's own repository.
    let mut server = Server::new();
    server.environment = EnvironmentName::new("staging").unwrap();
    server.looks.again();
    assert_eq!(server.look(None).unwrap(), None);
    assert_eq!(server.waiting(), Some(("missing", before, 2)));
}

#[test]
fn a_problem_of_another_environment_holds_nothing_back() {
    let mut server = Server::new();
    let trusted = server.site.trusted.clone();
    let unsigned = FakeCommit::default()
        .file("README.md", "?")
        .from(Some(&trusted));
    let refused = server.site.staging(unsigned);
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    let fetched = server.fetch();
    let look = server.look(Some(&fetched)).unwrap();
    assert_eq!((changed(look.as_ref()), server.commit()), (Some(1), two));
    let others: Vec<_> = { server.looks.problems().iter() }
        .map(|problem| {
            let Report::Held(update) = problem else {
                return None;
            };
            let refused = update
                .refusal
                .as_ref()
                .map(|refusal| refusal.commit.clone());
            Some((update.environment.as_str(), refused?))
        })
        .collect();
    assert_eq!(others, [Some(("staging", refused))]);
    assert_eq!(server.waiting(), None);
}

#[test]
fn files_changed_by_hand_are_left_and_the_commit_is_served() {
    let mut server = Server::new();
    server.clone.edit("README.md", Some(b"by hand"));
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    let fetched = server.fetch();
    let look = server.look(Some(&fetched)).unwrap();
    assert_eq!((changed(look.as_ref()), server.commit()), (Some(1), two));
    let [Report::WorkingCopy(left)] = server.looks.problems() else {
        panic!("{:?}", server.looks.problems());
    };
    assert!(left.contains("README.md"), "{left}");
    let copy = server.clone.working_copy();
    assert_eq!(
        copy.get("README.md").map(Vec::as_slice),
        Some(&b"by hand"[..])
    );
}

#[test]
fn whatever_fails_is_tried_again_with_the_next_look() {
    let failure = || GitError::Damaged {
        reason: "told to fail".to_owned(),
    };
    let mut failed = 0;
    for calls in 0.. {
        let mut server = Server::new();
        let two = server.site.main(server.post("two", &post("two", "2\n")));
        let fetched = server.fetch();
        server.site.fakes.fail_after(calls, failure());
        let first = server.look(Some(&fetched));
        // What cannot be read waits, and is no error.
        if first.is_err() || server.commit() != two {
            failed += 1;
            // Whatever had been done by then.
            let _ = server.look(None).unwrap();
            if server.commit() != two {
                let _ = server.look(Some(&fetched)).unwrap();
            }
        }
        assert_eq!(server.commit(), two, "{calls}");
        assert_eq!(server.waiting(), None, "{calls}");
        if first.is_ok() && server.site.fakes.calls().len() < calls {
            break;
        }
    }
    assert!(failed > 10, "{failed}");
}

#[test]
fn a_full_disk_leaves_what_is_served_and_the_next_look_tries_again() {
    let mut server = Server::new();
    let before = server.commit();
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    server.by_hand(&two);
    // What cannot be opened afterwards is taken up again too.
    let whole = std::mem::take(&mut server.store);
    server.store = FakeIndexStore::default().failing_commit();
    let error = server.look(None).unwrap_err();
    assert!(matches!(error, RebuildError::Index(_)), "{error:?}");
    assert_eq!((server.commit(), server.waiting()), (before, None));
    server.store = whole;
    assert_eq!(changed_after(&mut server), Some(1));
    assert_eq!(server.commit(), two);
    server.looks.again();
    assert_eq!(server.look(None).unwrap(), None);
}

#[test]
fn the_record_of_verified_commits_moves_with_them() {
    let mut server = Server::new();
    let two = server.site.main(server.post("two", &post("two", "2\n")));
    server.by_hand(&two);
    let _ = server.look(None).unwrap();
    let main = server.site.names.main.clone();
    assert_eq!(
        server.clone.verified().unwrap(),
        VerifiedRecord::default().with(main, two)
    );
}
