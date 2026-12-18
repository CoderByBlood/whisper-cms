//! Contract tests of `rebuild_index` with the fakes (research R4, R6; FR-001, FR-008, FR-016,
//! FR-017).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use application::content::{ContentFile, FrontMatterFormat, write_content_file};
use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
    IndexedItem, RebuildError, rebuild_index,
};
use application::repository::{BranchMove, GitError, SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, RepositorySource, TimeZoneName};
use domain::content::{ContentId, ContentKind};
use domain::repository::{CommitId, UncommittedChange, VerifiedRecord};
use testkit::content::{
    SAMPLE_INDEXED_TERMS, SAMPLE_ZONE, sample_indexed_items, sample_indexed_terms,
    sample_taxonomies, sample_term_files,
};
use testkit::fakes::{
    FakeCredentials, FakeFrontMatter, FakeIndexStore, FakeMetrics, FakeRepositories, FakeRepository,
};

/// A site: a fake source and a clone of it whose `main` is checked out and verified.
struct Site {
    repositories: FakeRepositories,
    source: RepositorySource,
    clone: FakeRepository,
    commit: CommitId,
    front_matter: FakeFrontMatter,
}

fn main() -> BranchName {
    BranchName::new("main").unwrap()
}

fn zone() -> TimeZoneName {
    TimeZoneName::parse(SAMPLE_ZONE).unwrap()
}

/// The files of `items`, written in TOML front matter.
fn files(front_matter: &FakeFrontMatter, items: &[IndexedItem]) -> Vec<(String, Vec<u8>)> {
    items
        .iter()
        .map(|indexed| {
            let file = ContentFile {
                format: FrontMatterFormat::Toml,
                item: indexed.item.clone(),
                body: indexed.body.clone(),
            };
            let id = indexed.item.id();
            (
                format!("content/{}/{}.md", id.kind().folder(), id.path().as_str()),
                write_content_file(front_matter, &file).into_bytes(),
            )
        })
        .collect()
}

impl Site {
    /// A site whose commit holds the sample items, `site.toml`, and `extra`.
    fn new(extra: &[(&str, &[u8])]) -> Self {
        let repositories = FakeRepositories::default();
        let source = RepositorySource::Local(PathBuf::from("/source"));
        let front_matter = FakeFrontMatter::default();
        let mut written = files(&front_matter, &sample_indexed_items());
        written.extend(sample_term_files(&front_matter));
        let mut all: Vec<(&str, &[u8])> = written
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect();
        all.push(("site.toml", b"title = 1\n"));
        all.push(("README.md", b"readme\n"));
        all.extend_from_slice(extra);
        let commit = repositories.remote(&source).commit(&main(), &all);
        let clone = repositories
            .clone_from(
                &source,
                Path::new("/sites/site"),
                &commit,
                &FakeCredentials::default(),
            )
            .unwrap();
        clone
            .record_verified(&VerifiedRecord::default().with(main(), commit.clone()))
            .unwrap();
        Self {
            repositories,
            source,
            clone,
            commit,
            front_matter,
        }
    }

    fn rebuild(
        &self,
        store: &impl IndexStore,
    ) -> Result<application::index::Rebuilt, RebuildError> {
        rebuild_index(
            &self.clone,
            &self.front_matter,
            store,
            &FakeMetrics::default(),
            &zone(),
            &testkit::content::sample_taxonomies(),
            None,
        )
    }
}

/// A store holding an earlier index, to show a refused rebuild leaves it unchanged.
fn earlier() -> (FakeIndexStore, Vec<IndexedItem>) {
    let items: Vec<IndexedItem> = sample_indexed_items().into_iter().take(2).collect();
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        commit: CommitId::from_bytes([7; 20]),
        zone: zone(),
        posts: 2,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
    };
    (FakeIndexStore::default().with_index(build, &items), items)
}

fn unchanged(store: &FakeIndexStore, items: &[IndexedItem]) -> bool {
    store.commits() == 0 && store.committed_items().as_deref() == Some(items)
}

#[test]
fn a_rebuild_writes_every_item_with_its_body_and_the_build_record() {
    let site = Site::new(&[]);
    let store = FakeIndexStore::default();
    let rebuilt = site.rebuild(&store).unwrap();
    let mut expected = sample_indexed_items();
    expected.sort_by_key(|item| item.item.id());
    let posts = expected
        .iter()
        .filter(|item| item.item.kind() == ContentKind::Post)
        .count();
    assert_eq!(
        rebuilt.build,
        IndexBuild {
            schema_version: INDEX_SCHEMA_VERSION,
            commit: site.commit.clone(),
            zone: zone(),
            posts: u64::try_from(posts).unwrap(),
            pages: u64::try_from(expected.len() - posts).unwrap(),
            taxonomies: sample_taxonomies(),
        }
    );
    assert_eq!(store.committed_items(), Some(expected));
    assert_eq!(rebuilt.terms, u64::try_from(SAMPLE_INDEXED_TERMS).unwrap());
    let index = store.open().unwrap();
    let indexed: Vec<_> = sample_taxonomies()
        .iter()
        .flat_map(|taxonomy| index.terms(taxonomy.slug()).unwrap())
        .collect();
    let mut expected_terms = sample_indexed_terms();
    expected_terms.sort_by(|a, b| a.term.id().cmp(b.term.id()));
    let mut indexed_sorted = indexed;
    indexed_sorted.sort_by(|a, b| a.term.id().cmp(b.term.id()));
    assert_eq!(indexed_sorted, expected_terms);
    assert_eq!(store.open().unwrap().build(), &rebuilt.build);
}

/// A store that records the identities put, in order.
#[derive(Default)]
struct Recording {
    inner: FakeIndexStore,
    put: std::rc::Rc<RefCell<Vec<ContentId>>>,
}

struct RecordingRebuild {
    inner: <FakeIndexStore as IndexStore>::Rebuild,
    put: std::rc::Rc<RefCell<Vec<ContentId>>>,
}

impl IndexRebuild for RecordingRebuild {
    fn put(&mut self, item: &IndexedItem) -> Result<(), IndexError> {
        self.put.borrow_mut().push(item.item.id());
        self.inner.put(item)
    }

    fn put_term(&mut self, term: &application::index::IndexedTerm) -> Result<(), IndexError> {
        self.inner.put_term(term)
    }

    fn commit(self, build: &IndexBuild) -> Result<(), IndexError> {
        self.inner.commit(build)
    }
}

impl IndexStore for Recording {
    type Index = <FakeIndexStore as IndexStore>::Index;
    type Rebuild = RecordingRebuild;

    fn open(&self) -> Result<Self::Index, IndexError> {
        self.inner.open()
    }

    fn rebuild(&self) -> Result<RecordingRebuild, IndexError> {
        Ok(RecordingRebuild {
            inner: self.inner.rebuild()?,
            put: self.put.clone(),
        })
    }
}

#[test]
fn items_are_put_in_identity_order() {
    let site = Site::new(&[]);
    let store = Recording::default();
    let _ = site.rebuild(&store).unwrap();
    let put = store.put.borrow().clone();
    let mut sorted = put.clone();
    sorted.sort();
    assert_eq!(put, sorted);
    assert_eq!(put.len(), sample_indexed_items().len());
}

#[test]
fn a_site_without_content_builds_an_empty_index() {
    let repositories = FakeRepositories::default();
    let source = RepositorySource::Local(PathBuf::from("/source"));
    let commit = repositories
        .remote(&source)
        .commit(&main(), &[("site.toml", b"title = 1\n")]);
    let clone = repositories
        .clone_from(
            &source,
            Path::new("/sites/empty"),
            &commit,
            &FakeCredentials::default(),
        )
        .unwrap();
    clone
        .record_verified(&VerifiedRecord::default().with(main(), commit.clone()))
        .unwrap();
    let store = FakeIndexStore::default();
    let rebuilt = rebuild_index(
        &clone,
        &FakeFrontMatter::default(),
        &store,
        &FakeMetrics::default(),
        &zone(),
        &testkit::content::sample_taxonomies(),
        None,
    )
    .unwrap();
    assert_eq!((rebuilt.build.posts, rebuilt.build.pages), (0, 0));
    assert_eq!(store.committed_items(), Some(Vec::new()));
}

#[test]
fn a_missing_repository_is_refused_first() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    let missing = site.repositories.repository(Path::new("/sites/none"));
    let refused = rebuild_index(
        &missing,
        &site.front_matter,
        &store,
        &FakeMetrics::default(),
        &zone(),
        &testkit::content::sample_taxonomies(),
        None,
    );
    assert_eq!(refused, Err(RebuildError::NoRepository));
    assert!(unchanged(&store, &items));
}

#[test]
fn nothing_checked_out_is_refused() {
    let site = Site::new(&[]);
    site.clone.detach();
    let (store, items) = earlier();
    assert_eq!(site.rebuild(&store), Err(RebuildError::NothingCheckedOut));
    assert!(unchanged(&store, &items));
}

#[test]
fn an_unfinished_update_is_refused_before_verification() {
    let site = Site::new(&[]);
    let next = site
        .repositories
        .remote(&site.source)
        .commit(&main(), &[("content/posts/new.md", b"x")]);
    let _ = site
        .clone
        .fetch(&site.source, &[main()], &FakeCredentials::default())
        .unwrap();
    site.clone
        .move_branches(&[BranchMove {
            branch: main(),
            from: Some(site.commit.clone()),
            to: next.clone(),
        }])
        .unwrap();
    site.clone.interrupt_next_update();
    assert!(site.clone.update_working_copy().is_err());
    let (store, items) = earlier();
    // `next` is not verified either, but the unfinished update is reported first.
    assert_eq!(
        site.rebuild(&store),
        Err(RebuildError::UnfinishedUpdate { target: next })
    );
    assert!(unchanged(&store, &items));
}

#[test]
fn a_commit_outside_the_verified_history_is_refused() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    site.clone
        .record_verified(&VerifiedRecord::default())
        .unwrap();
    assert_eq!(
        site.rebuild(&store),
        Err(RebuildError::Unverified {
            commit: site.commit.clone()
        })
    );
    // A rewritten `main`: a commit whose history does not hold the checked-out one.
    let other = site.repositories.remote(&site.source).rewrite(&main());
    let _ = site
        .clone
        .fetch(&site.source, &[main()], &FakeCredentials::default())
        .unwrap();
    site.clone
        .record_verified(&VerifiedRecord::default().with(main(), other))
        .unwrap();
    assert_eq!(
        site.rebuild(&store),
        Err(RebuildError::Unverified {
            commit: site.commit.clone()
        })
    );
    assert!(unchanged(&store, &items));
}

#[test]
fn a_verified_descendant_covers_the_checked_out_commit() {
    let site = Site::new(&[]);
    let next = site
        .repositories
        .remote(&site.source)
        .commit(&main(), &[("README.md", b"more\n")]);
    let _ = site
        .clone
        .fetch(&site.source, &[main()], &FakeCredentials::default())
        .unwrap();
    site.clone
        .record_verified(&VerifiedRecord::default().with(main(), next))
        .unwrap();
    assert!(site.rebuild(&FakeIndexStore::default()).is_ok());
}

#[test]
fn uncommitted_changes_to_settings_policy_or_content_are_refused() {
    for (path, change) in [
        (
            "content/posts/new.md",
            UncommittedChange::Added {
                path: "content/posts/new.md".to_owned(),
            },
        ),
        (
            "site.toml",
            UncommittedChange::Changed {
                path: "site.toml".to_owned(),
            },
        ),
        (
            "policy/roles.toml",
            UncommittedChange::Added {
                path: "policy/roles.toml".to_owned(),
            },
        ),
    ] {
        let site = Site::new(&[]);
        site.clone.edit(path, Some(b"edited\n"));
        let (store, items) = earlier();
        assert_eq!(
            site.rebuild(&store),
            Err(RebuildError::Uncommitted(vec![change]))
        );
        assert!(unchanged(&store, &items));
    }
}

#[test]
fn other_uncommitted_changes_do_not_matter() {
    let site = Site::new(&[]);
    site.clone.edit("README.md", Some(b"edited\n"));
    site.clone.edit("content/.notes", Some(b"notes\n"));
    assert!(site.rebuild(&FakeIndexStore::default()).is_ok());
}

#[test]
fn invalid_content_is_refused_with_the_problems_of_the_check() {
    let site = Site::new(&[("content/posts/broken.md", b"no front matter")]);
    let (store, items) = earlier();
    let Err(RebuildError::Invalid(invalid)) = site.rebuild(&store) else {
        panic!("the rebuild was not refused as invalid");
    };
    assert_eq!(invalid.files.len(), 1);
    assert_eq!(
        invalid.files.first().map(|(file, _)| file.clone()),
        Some(PathBuf::from("content/posts/broken.md"))
    );
    assert!(unchanged(&store, &items));
}

#[test]
fn a_failing_put_leaves_the_previous_index() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    let store = store.failing_put_after(3);
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Index(IndexError::Unwritable { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn a_failing_term_put_leaves_the_previous_index() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    let store = store.failing_put_term();
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Index(IndexError::Unwritable { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn an_index_in_use_is_refused() {
    let site = Site::new(&[]);
    let store = FakeIndexStore::default().held_by_another_process();
    assert_eq!(
        site.rebuild(&store),
        Err(RebuildError::Index(IndexError::InUse))
    );
}

#[test]
fn a_repository_that_cannot_be_read_is_a_git_error() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    site.repositories.fail(
        "verified",
        GitError::Damaged {
            reason: "broken".to_owned(),
        },
    );
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Git(GitError::Damaged { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn a_body_that_cannot_be_read_again_fails_the_rebuild() {
    // The calls of a rebuild, from a site built the same way.
    let probe = Site::new(&[]);
    let before = probe.repositories.calls().len();
    let _ = probe.rebuild(&FakeIndexStore::default()).unwrap();
    let calls = probe.repositories.calls();
    let rebuild = calls.get(before..).unwrap();
    // The first pass reads every item and every term file.
    let reads = sample_indexed_items().len() + sample_term_files(&probe.front_matter).len();
    // The first read of the second pass.
    let at = rebuild
        .iter()
        .enumerate()
        .filter(|(_, call)| **call == "read")
        .nth(reads)
        .map(|(at, _)| at)
        .unwrap();
    let site = Site::new(&[]);
    let (store, items) = earlier();
    site.repositories.fail_after(
        at,
        GitError::Damaged {
            reason: "broken".to_owned(),
        },
    );
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Git(GitError::Damaged { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn each_error_has_a_stable_kind_and_a_message() {
    let commit = CommitId::from_bytes([1; 20]);
    let cases = [
        (RebuildError::NoRepository, "no_repository", "whisper init"),
        (
            RebuildError::NothingCheckedOut,
            "nothing_checked_out",
            "whisper pull",
        ),
        (
            RebuildError::UnfinishedUpdate {
                target: commit.clone(),
            },
            "unfinished_update",
            "whisper pull",
        ),
        (
            RebuildError::Unverified { commit },
            "unverified",
            "whisper pull",
        ),
        (
            RebuildError::Uncommitted(Vec::new()),
            "uncommitted",
            "commit or discard",
        ),
        (
            RebuildError::Invalid(application::configuration::Invalid::new(Vec::new())),
            "invalid",
            "",
        ),
        (
            RebuildError::Git(GitError::Damaged {
                reason: "broken".to_owned(),
            }),
            "damaged",
            "broken",
        ),
        (RebuildError::Index(IndexError::InUse), "in_use", "wait"),
        (
            RebuildError::Index(IndexError::Unwritable {
                path: PathBuf::from("/x"),
                reason: "denied".to_owned(),
            }),
            "unwritable",
            "denied",
        ),
        (
            RebuildError::Index(IndexError::Missing),
            "io",
            "whisper rebuild-index",
        ),
    ];
    for (error, kind, message) in cases {
        assert_eq!(error.kind(), kind);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn a_commit_that_fails_fails_the_rebuild() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    let store = store.failing_commit();
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Index(IndexError::Damaged { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn each_precondition_that_cannot_be_read_is_a_git_error() {
    for operation in ["unfinished_update", "contains", "uncommitted"] {
        let site = Site::new(&[]);
        site.repositories.fail(
            operation,
            GitError::Damaged {
                reason: "broken".to_owned(),
            },
        );
        assert!(
            matches!(
                site.rebuild(&FakeIndexStore::default()),
                Err(RebuildError::Git(GitError::Damaged { .. }))
            ),
            "{operation}"
        );
    }
}

/// From when visitors see the item at `id`, written as a date-time in the sample zone.
fn from(text: &str) -> domain::content::VisibleFrom {
    let written = domain::content::WrittenDate::parse(text).unwrap();
    let date = domain::content::ContentDate::new(written, &zone()).unwrap();
    domain::content::VisibleFrom::From(date.instant())
}

#[test]
fn each_item_is_put_visible_from_its_status_date_and_pages_above_it() {
    use domain::content::VisibleFrom::{Always, Never};
    let site = Site::new(&[]);
    let store = FakeIndexStore::default();
    site.rebuild(&store).unwrap();
    let index = store.open().unwrap();
    let visible_from = |kind, at: &str| {
        let path = domain::content::ContentPath::new(at).unwrap();
        index
            .get(&ContentId::new(kind, path))
            .unwrap()
            .unwrap()
            .visible_from
    };
    let expected = [
        // Posts: drafts and private posts never; published and scheduled ones from their date.
        (ContentKind::Post, "draft", Never),
        (ContentKind::Post, "2026/notes", Never),
        (ContentKind::Post, "2026/same-day-a", from("2026-03-01")),
        (
            ContentKind::Post,
            "2027/coming",
            from("2027-02-01T08:00:00Z"),
        ),
        // A published page without a date always, and a draft page under it never.
        (ContentKind::Page, "about", Always),
        (ContentKind::Page, "about/team", Never),
        // Published pages under a draft page never.
        (ContentKind::Page, "docs/guide", Never),
        (ContentKind::Page, "docs/guide/start", Never),
        // A page scheduled earlier than its parent from the parent's date.
        (ContentKind::Page, "events/launch", from("2027-03-01")),
        // An undated published page from its dated parent's date.
        (
            ContentKind::Page,
            "news/archive",
            from("2026-01-01T12:00:00Z"),
        ),
    ];
    for (kind, at, visible) in expected {
        assert_eq!(visible_from(kind, at), visible, "{at}");
    }
}
