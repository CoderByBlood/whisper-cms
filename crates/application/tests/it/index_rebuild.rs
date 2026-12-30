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
use domain::content::{ContentId, ContentItem, ContentKind, Post};
use domain::repository::{CommitId, UncommittedChange, VerifiedRecord};
use testkit::content::{
    SAMPLE_INDEXED_TERMS, SAMPLE_ZONE, sample_indexed_items, sample_indexed_terms,
    sample_taxonomies, sample_term_files,
};
use testkit::fakes::{
    FakeConfigurationFiles, FakeCredentials, FakeFrontMatter, FakeIndexStore, FakeMetrics,
    FakeRepositories, FakeRepository,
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
                // As some systems write it, while an item's path is always composed.
                id.to_string().replace('\u{fc}', "u\u{308}"),
                write_content_file(front_matter, &file).into_bytes(),
            )
        })
        .collect()
}

impl Site {
    /// A site whose commit holds the sample items, `site.toml`, and `extra`.
    fn new(extra: &[(&str, &[u8])]) -> Self {
        Self::with(&[], extra)
    }

    /// A site whose commit holds the sample items, `items`, `site.toml`, and `extra`.
    fn with(items: &[IndexedItem], extra: &[(&str, &[u8])]) -> Self {
        let repositories = FakeRepositories::default();
        let source = RepositorySource::Local(PathBuf::from("/source"));
        let front_matter = FakeFrontMatter::default();
        let all_items: Vec<IndexedItem> = sample_indexed_items()
            .into_iter()
            .chain(items.iter().cloned())
            .collect();
        let mut written = files(&front_matter, &all_items);
        written.extend(sample_term_files(&front_matter));
        let mut all: Vec<(&str, &[u8])> = written
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect();
        all.push(("site.toml", b"title = 1\n"));
        all.push(("README.md", b"readme\n"));
        all.extend(testkit::content::SAMPLE_MEDIA.map(|path| (path, testkit::content::MEDIUM)));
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
            &FakeConfigurationFiles::default(),
            application::content::Formats {
                front_matter: &self.front_matter,
                markup: &testkit::fakes::FakeMarkup,
            },
            store,
            &FakeMetrics::default(),
            application::content::SiteRules {
                zone: &zone(),
                taxonomies: &testkit::content::sample_taxonomies(),
                types: &domain::content::ContentTypes::default(),
                permalinks: &domain::address::Permalinks::default(),
                redirects: testkit::content::default_redirects(),
                base: testkit::content::sample_base(),
                html: testkit::content::default_html(),
                language: None,
                components: domain::component::Components::NONE,
                library: &testkit::content::sample_library(),
                files: domain::discovery::DiscoveryFiles::default(),
                icon: None,
            },
            None,
        )
    }
}

/// A store holding an earlier index, to show a refused rebuild leaves it unchanged.
fn earlier() -> (FakeIndexStore, Vec<IndexedItem>) {
    let items: Vec<IndexedItem> = sample_indexed_items().into_iter().take(2).collect();
    let build = IndexBuild {
        schema_version: INDEX_SCHEMA_VERSION,
        program: application::index::PROGRAM.to_owned(),
        commit: CommitId::from_bytes([7; 20]),
        zone: zone(),
        posts: 2,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(testkit::content::sample_base()),
        authors: domain::configuration::Fingerprint::of(b"ana"),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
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
            program: application::index::PROGRAM.to_owned(),
            commit: site.commit.clone(),
            zone: zone(),
            posts: u64::try_from(posts).unwrap(),
            pages: u64::try_from(expected.len() - posts).unwrap(),
            taxonomies: sample_taxonomies(),
            types: domain::content::ContentTypes::default(),
            custom: std::collections::BTreeMap::new(),
            permalinks: domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects()
                .digest(testkit::content::sample_base()),
            html: domain::html::PermittedHtml::built_in().digest(),
            components: domain::component::Components::NONE.digest(),
            library: testkit::content::sample_library().digest(testkit::content::sample_base()),
            // Without a policy, anyone may be an author.
            authors: domain::configuration::Fingerprint::of(b"*"),
            from_library: rebuilt.build.from_library.clone(),
            not_shown: application::index::UsesNotShown::default(),
            language: None,
            former_page_bases: Vec::new(),
            line: 1,
            digest: rebuilt.build.digest,
        }
    );
    // Two samples name pictures of the one, and one a sound of the other.
    let used = rebuilt.build.from_library.iter();
    let used: Vec<_> = used
        .map(|(source, files)| format!("{source} {files}"))
        .collect();
    assert_eq!(used, ["photos 1", "sounds 1"]);
    let unaddressed: Option<Vec<IndexedItem>> = store.committed_items().map(|items| {
        items
            .into_iter()
            .map(|item| item.with_address(None))
            .collect()
    });
    assert_eq!(unaddressed, Some(expected));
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

fn address(segments: &[&str]) -> domain::address::Address {
    domain::address::Address::new(segments).unwrap()
}

#[test]
fn a_rebuild_stores_the_address_of_each_item_term_and_listing() {
    use domain::address::Target;
    let site = Site::new(&[]);
    let store = FakeIndexStore::default();
    let rebuilt = site.rebuild(&store).unwrap();
    let items = store.committed_items().unwrap();
    let address_of = |path: &str| {
        items
            .iter()
            .find(|item| item.item.id().path().as_str() == path)
            .and_then(|item| item.address.clone())
    };
    // A post at its date in the site's time zone, a page under its parents' slugs, and no
    // address for a post without a date for its structure's `{year}`.
    assert_eq!(
        address_of("2026/hello"),
        Some(address(&["2026", "12", "17", "hello-world"]))
    );
    assert_eq!(address_of("about"), Some(address(&["about"])));
    assert_eq!(
        address_of("about/team"),
        Some(address(&["about", "équipe"]))
    );
    assert_eq!(address_of("undated-a"), None);
    let index = store.open().unwrap();
    for item in &items {
        if let Some(address) = &item.address {
            assert_eq!(
                index.by_address(&address.key()).unwrap(),
                Some(Target::Item(item.item.id())),
                "{address}"
            );
        }
    }
    let terms = sample_indexed_terms();
    for term in &terms {
        assert_eq!(
            index.by_address(&term.address.key()).unwrap(),
            Some(Target::Term(term.term.id().clone()))
        );
    }
    // The posts' listing is the home address; pages have none.
    assert_eq!(
        index.by_address(&address(&[]).key()).unwrap(),
        Some(Target::Listing(ContentKind::Post))
    );
    let addressed = items.iter().filter(|item| item.address.is_some()).count();
    assert_eq!(
        rebuilt.addresses,
        u64::try_from(addressed + terms.len() + 1).unwrap()
    );
}

#[test]
fn a_post_s_address_takes_its_first_category_or_the_default() {
    let site = Site::new(&[]);
    let store = FakeIndexStore::default();
    let permalinks = domain::address::Permalinks {
        posts: domain::address::Structure::parse("/{category}/{slug}/").unwrap(),
        ..domain::address::Permalinks::default()
    };
    rebuild_index(
        &site.clone,
        &FakeConfigurationFiles::default(),
        application::content::Formats {
            front_matter: &site.front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &store,
        &FakeMetrics::default(),
        application::content::SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &permalinks,
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: &testkit::content::sample_library(),
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    )
    .unwrap();
    let items = store.committed_items().unwrap();
    let address_of = |path: &str| {
        items
            .iter()
            .find(|item| item.item.id().path().as_str() == path)
            .and_then(|item| item.address.clone())
    };
    // `rust` names `guides/rust` by its last slug; the first category listed is taken; a post
    // without categories has none, as the samples have no default category.
    assert_eq!(
        address_of("2026/hello"),
        Some(address(&["guides", "rust", "hello-world"]))
    );
    assert_eq!(
        address_of("2026/same-day-a"),
        Some(address(&["guides", "rust", "same-day-a"]))
    );
    assert_eq!(address_of("2027/soon"), Some(address(&["news", "soon"])));
    assert_eq!(address_of("undated-a"), None);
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
    fn put_state(
        &mut self,
        name: &application::index::RecordName,
        state: &application::index::RecordState,
    ) -> Result<(), application::index::IndexError> {
        self.inner.put_state(name, state)
    }

    fn put_asked(
        &mut self,
        id: &ContentId,
        asked: &std::collections::BTreeSet<application::index::Asked>,
    ) -> Result<(), application::index::IndexError> {
        self.inner.put_asked(id, asked)
    }

    fn put_former(
        &mut self,
        target: &domain::address::Target,
        former: &[application::index::FormerAddress],
    ) -> Result<(), application::index::IndexError> {
        self.inner.put_former(target, former)
    }

    fn put_pattern(
        &mut self,
        name: &domain::content::PatternName,
        body: &str,
    ) -> Result<(), IndexError> {
        self.inner.put_pattern(name, body)
    }

    fn put(
        &mut self,
        item: &IndexedItem,
        words: Option<&domain::search::ItemWords>,
    ) -> Result<(), IndexError> {
        self.put.borrow_mut().push(item.item.id());
        self.inner.put(item, words)
    }

    fn put_content(
        &mut self,
        id: &ContentId,
        content: &application::index::StoredContent,
    ) -> Result<(), IndexError> {
        self.inner.put_content(id, content)
    }

    fn put_term(&mut self, term: &application::index::IndexedTerm) -> Result<(), IndexError> {
        self.inner.put_term(term)
    }

    fn put_address(
        &mut self,
        address: &domain::address::Address,
        target: &domain::address::Target,
    ) -> Result<(), IndexError> {
        self.inner.put_address(address, target)
    }

    fn put_redirect(
        &mut self,
        redirect: &domain::redirect::StoredRedirect,
    ) -> Result<(), IndexError> {
        self.inner.put_redirect(redirect)
    }

    fn commit(self, build: &IndexBuild) -> Result<(), IndexError> {
        self.inner.commit(build)
    }
}

impl IndexStore for Recording {
    type Index = <FakeIndexStore as IndexStore>::Index;
    type Rebuild = RecordingRebuild;
    type Update = <FakeIndexStore as IndexStore>::Update;

    fn update(
        &self,
        types: &domain::content::ContentTypes,
    ) -> Result<Self::Update, application::index::IndexError> {
        self.inner.update(types)
    }

    fn tidy(&self) -> Result<(), application::index::IndexError> {
        self.inner.tidy()
    }

    fn open(&self) -> Result<Self::Index, IndexError> {
        self.inner.open()
    }

    fn rebuild(
        &self,
        types: &domain::content::ContentTypes,
    ) -> Result<RecordingRebuild, IndexError> {
        Ok(RecordingRebuild {
            inner: self.inner.rebuild(types)?,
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
fn a_file_is_read_by_its_own_name_though_the_item_s_is_composed() {
    let path = domain::content::ContentPath::new("z\u{fc}ge").unwrap();
    let mut item = sample_indexed_items()
        .into_iter()
        .find(|item| item.item.id().kind() == ContentKind::Post)
        .unwrap();
    let mut details = item.item.details().clone();
    details.slug = domain::content::Slug::new("trains").unwrap();
    item.item = ContentItem::Post(Post::new(ContentKind::Post, path, details, false).unwrap());
    let site = Site::with(&[item.clone()], &[]);
    let store = FakeIndexStore::default();
    site.rebuild(&store).unwrap();
    let found = store.open().unwrap().get(&item.item.id()).unwrap();
    assert_eq!(found.unwrap().body, item.body);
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
        &FakeConfigurationFiles::default(),
        application::content::Formats {
            front_matter: &FakeFrontMatter::default(),
            markup: &testkit::fakes::FakeMarkup,
        },
        &store,
        &FakeMetrics::default(),
        application::content::SiteRules {
            zone: &zone(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: &testkit::content::sample_library(),
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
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
        &FakeConfigurationFiles::default(),
        application::content::Formats {
            front_matter: &site.front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &store,
        &FakeMetrics::default(),
        application::content::SiteRules {
            zone: &zone(),
            taxonomies: &testkit::content::sample_taxonomies(),
            types: &domain::content::ContentTypes::default(),
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: &testkit::content::sample_library(),
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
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
fn uncommitted_changes_to_what_an_index_is_made_of_are_refused() {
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
        (
            "extensions/acme/cards/module.wasm",
            UncommittedChange::Added {
                path: "extensions/acme/cards/module.wasm".to_owned(),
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
fn a_failing_address_put_leaves_the_previous_index() {
    let site = Site::new(&[]);
    let (store, items) = earlier();
    let store = store.failing_put_address();
    assert!(matches!(
        site.rebuild(&store),
        Err(RebuildError::Index(IndexError::Unwritable { .. }))
    ));
    assert!(unchanged(&store, &items));
}

#[test]
fn a_second_rebuild_is_refused() {
    let site = Site::new(&[]);
    let store = FakeIndexStore::default().being_rebuilt();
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
    // The reads of the second pass: of each body, and of each medium that an item names.
    let second = rebuild
        .iter()
        .enumerate()
        .filter(|(_, call)| **call == "read")
        .skip(reads);
    let second: Vec<_> = second.map(|(at, _)| at).collect();
    assert!(second.len() > sample_indexed_items().len(), "{rebuild:?}");
    for at in second {
        let site = Site::new(&[]);
        let (store, items) = earlier();
        site.repositories.fail_after(
            at,
            GitError::Damaged {
                reason: "broken".to_owned(),
            },
        );
        assert!(
            matches!(
                site.rebuild(&store),
                Err(RebuildError::Git(GitError::Damaged { .. }))
            ),
            "{at}"
        );
        assert!(unchanged(&store, &items));
    }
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

/// `indexed` without any terms: the custom samples copy terms of taxonomies that classify posts
/// and pages only.
fn without_terms(indexed: IndexedItem) -> IndexedItem {
    use domain::content::{Assignments, ContentItem, Details, Page, Post};
    let strip = |details: &Details| Details {
        terms: Assignments::default(),
        ..details.clone()
    };
    let item = match &indexed.item {
        ContentItem::Post(post) => ContentItem::Post(
            Post::new(
                post.kind(),
                post.path().clone(),
                strip(post.details()),
                post.sticky(),
            )
            .unwrap(),
        ),
        ContentItem::Page(page) => ContentItem::Page(
            Page::new(
                page.kind(),
                page.path().clone(),
                strip(page.details()),
                page.parent().cloned(),
            )
            .unwrap(),
        ),
    };
    IndexedItem {
        item,
        terms: Vec::new(),
        ..indexed
    }
}

#[test]
fn custom_items_are_written_and_counted_by_kind_and_the_build_records_the_types() {
    let custom: Vec<IndexedItem> = testkit::content::sample_custom_items()
        .into_iter()
        .map(without_terms)
        .collect();
    let site = Site::with(&custom, &[]);
    let store = FakeIndexStore::default();
    // The docs' listing at `/handbook/`, as the sample page `docs` is at `/docs/`.
    let types = testkit::resolution::addressable_types();
    let rebuilt = rebuild_index(
        &site.clone,
        &FakeConfigurationFiles::default(),
        application::content::Formats {
            front_matter: &site.front_matter,
            markup: &testkit::fakes::FakeMarkup,
        },
        &store,
        &FakeMetrics::default(),
        application::content::SiteRules {
            zone: &zone(),
            taxonomies: &sample_taxonomies(),
            types: &types,
            permalinks: &domain::address::Permalinks::default(),
            redirects: testkit::content::default_redirects(),
            base: testkit::content::sample_base(),
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: &testkit::content::sample_library(),
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        },
        None,
    )
    .unwrap();
    let count = |kind: ContentKind| {
        u64::try_from(
            custom
                .iter()
                .filter(|item| item.item.kind() == kind)
                .count(),
        )
        .unwrap()
    };
    let slug = |text: &str| domain::content::TypeSlug::new(text).unwrap();
    assert_eq!(rebuilt.build.types, types);
    assert_eq!(
        rebuilt.build.custom,
        std::collections::BTreeMap::from([
            (slug("docs"), count(ContentKind::Custom(slug("docs")))),
            (slug("recipes"), count(ContentKind::Custom(slug("recipes")))),
        ])
    );
    let samples = sample_indexed_items();
    assert_eq!(
        (rebuilt.build.posts + rebuilt.build.pages),
        u64::try_from(samples.len()).unwrap()
    );
    // Each custom item is written under its kind, visible when the post or page it copies is.
    let committed = store.committed_items().unwrap();
    for expected in &custom {
        let found = committed
            .iter()
            .find(|item| item.item.id() == expected.item.id())
            .unwrap();
        assert_eq!(&found.clone().with_address(None), expected);
    }
    assert_eq!(committed.len(), samples.len() + custom.len());
    // A dated type's item is at `/<base>/{slug}/`, a hierarchical one's under its parents' slugs.
    let address_of = |kind: &str, path: &str| {
        committed
            .iter()
            .find(|item| {
                item.item.kind() == ContentKind::Custom(slug(kind))
                    && item.item.id().path().as_str() == path
            })
            .and_then(|item| item.address.clone())
    };
    assert_eq!(
        address_of("recipes", "2026/hello"),
        Some(address(&["recipes", "hello-world"]))
    );
    assert_eq!(
        address_of("docs", "about/team"),
        Some(address(&["handbook", "about", "équipe"]))
    );
}

mod redirects {
    //! The redirects a rebuild stores (specs/015-redirects research R4).

    use application::index::{ContentIndex, IndexStore, RebuildError, Rebuilt};
    use application::repository::GitError;
    use testkit::content::sample_base;
    use testkit::fakes::FakeIndexStore;

    use crate::history::{History, SITE, post, published, target};

    const HELLO: &str = "content/posts/hello.md";
    const OTHER: &str = "content/posts/other.md";

    /// The redirects `store` holds, in words.
    fn stored(store: &FakeIndexStore) -> Vec<String> {
        let found = store.open().unwrap().redirects(None, u64::MAX).unwrap();
        found
            .iter()
            .map(|redirect| {
                let declared = redirect
                    .declared()
                    .map(|declared| format!("declared {}", declared.to().written(sample_base())));
                let holders = redirect.holders().iter().map(|h| target(&h.target));
                let all: Vec<String> = declared.into_iter().chain(holders).collect();
                format!("{}: {}", redirect.address(), all.join(", "))
            })
            .collect()
    }

    fn counts(rebuilt: &Rebuilt) -> (u64, u64) {
        (rebuilt.declared, rebuilt.automatic)
    }

    #[test]
    fn addresses_that_changed_are_stored_and_counted() {
        let history = History::of(&[
            &[
                ("site.toml", SITE),
                (HELLO, &post("one", "Hi\n")),
                (OTHER, &post("gone", "Other\n")),
                ("content/posts/stays.md", &post("stays", "Stays\n")),
            ],
            &[
                (HELLO, &post("two", "Hi\n")),
                (OTHER, ""),
                ("content/posts/stays.md", &post("stays", "Edited\n")),
            ],
            // It has its first address again: that is its own, and the one between is not.
            &[(HELLO, &post("one", "Hi\n"))],
        ]);
        let (store, rebuilt) = history.index(SITE);
        assert_eq!(stored(&store), ["/2025/01/02/two/: post hello"]);
        assert_eq!(counts(&rebuilt), (0, 1));
    }

    #[test]
    fn a_holder_without_an_address_is_kept() {
        // Still an item, though with no date for its address: no visitor sees it.
        let undated = published("slug = \"one\"", "Hi\n").replace("published", "draft");
        let history = History::of(&[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &undated)],
        ]);
        let (store, _) = history.index(SITE);
        assert_eq!(stored(&store), ["/2025/01/02/one/: post hello"]);
    }

    #[test]
    fn declared_redirects_are_stored_and_decide_which_automatic_ones_are() {
        let tagged = |slug: &str| {
            published(
                &format!(
                    "slug = \"{slug}\"\ndate = 2025-01-02T00:00:00Z\ntags = [\"fast\", \"small\"]"
                ),
                "Hi\n",
            )
        };
        let after = format!(
            "{SITE}[permalinks]\ntag_base = \"label\"\n\
             [[redirects]]\nfrom = \"/old/\"\nto = \"/2025/\"\nbelow = true\n\
             [[redirects]]\nfrom = \"/Tag/Fast/\"\nto = \"/2025/\"\n\
             [[redirects]]\nfrom = \"/2025/01/02/one/\"\nto = \"/2025/\"\n"
        );
        let history = History::of(&[
            &[
                ("site.toml", SITE),
                (HELLO, &tagged("one")),
                ("content/pages/old.md", &published("", "Old\n")),
            ],
            &[
                ("site.toml", &after),
                (HELLO, &tagged("two")),
                (
                    "content/pages/old.md",
                    &published("slug = \"new\"", "Old\n"),
                ),
            ],
        ]);
        let (store, rebuilt) = history.index(&after);
        assert_eq!(
            stored(&store),
            [
                // An item's at exactly a declared one, and below one of everything, is left out.
                "/2025/01/02/one/: declared https://example.com/2025/",
                "/old/: declared https://example.com/2025/",
                // An archive's stays: its numbered pages are still answered.
                "/Tag/Fast/: declared https://example.com/2025/, term tags fast",
                "/tag/small/: term tags small",
            ]
        );
        assert_eq!(counts(&rebuilt), (3, 2));
        assert_eq!(
            rebuilt.build.redirects,
            crate::history::settings(&after)
                .redirects()
                .digest(sample_base())
        );
    }

    #[test]
    fn former_page_bases_are_in_the_build_record() {
        let before = format!("{SITE}[permalinks]\npage_base = \"seite\"\n");
        let history = History::of(&[&[("site.toml", &before)], &[("site.toml", SITE)]]);
        let (_, rebuilt) = history.index(SITE);
        let bases: Vec<&str> = rebuilt
            .build
            .former_page_bases
            .iter()
            .map(domain::address::Segment::as_str)
            .collect();
        assert_eq!(bases, ["seite"]);
    }

    #[test]
    fn any_commit_can_be_indexed_whatever_is_checked_out() {
        let history = History::of(&[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &post("two", "Hi\n"))],
        ]);
        let commits = history.commits();
        let clone = history.cloned();
        let checked_out = history.index(SITE).1.build;
        // What stops `rebuild_index`: an altered working copy, and nothing checked out.
        clone.edit(HELLO, Some(b"changed"));
        clone.detach();
        let earlier = history.index_commit(&clone, &commits[0], SITE).build;
        assert_eq!((&earlier.commit, earlier.posts), (&commits[0], 1));
        let later = history.index_commit(&clone, &commits[1], SITE).build;
        assert_eq!(later, checked_out);
        assert_ne!(later.digest, earlier.digest);
    }

    #[test]
    fn the_digest_is_of_everything_the_index_holds() {
        let digest = |site: &str, hello: &str| {
            let history = History::of(&[&[("site.toml", site), (HELLO, hello)]]);
            history.index(site).1.build.digest
        };
        let first = digest(SITE, &post("one", "Hi\n"));
        assert_eq!(digest(SITE, &post("one", "Hi\n")), first);
        let with = |settings: &str| digest(&format!("{SITE}{settings}"), &post("one", "Hi\n"));
        let digests = [
            first,
            digest(SITE, &post("one", "Ho\n")),
            digest(SITE, &post("two", "Hi\n")),
            with("[permalinks]\nposts = \"/{slug}/\"\n"),
            with(
                "[taxonomies.moods]\nname = \"Moods\"\nkinds = [\"posts\"]\nbase = \"m\"\n[[redirects]]\nfrom = \"/a/\"\nto = \"/b/\"\n",
            ),
            with("[[redirects]]\nfrom = \"/a/\"\nto = \"/c/\"\n"),
            History::of(&[
                &[(
                    "site.toml",
                    &format!("{SITE}[permalinks]\npage_base = \"seite\"\n"),
                )],
                &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            ])
            .index(SITE)
            .1
            .build
            .digest,
        ];
        let distinct: std::collections::BTreeSet<_> = digests.iter().collect();
        assert_eq!(distinct.len(), digests.len());
    }

    #[test]
    fn a_site_without_automatic_redirects_reads_no_history() {
        let off = format!(
            "{SITE}[permalinks]\nautomatic_redirects = false\n\
             [[redirects]]\nfrom = \"/a/\"\nto = \"/b/\"\n"
        );
        let history = History::of(&[
            &[("site.toml", &off), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &post("two", "Hi\n"))],
        ]);
        let (store, rebuilt) = history.index(&off);
        assert_eq!(stored(&store), ["/a/: declared https://example.com/b/"]);
        assert_eq!(counts(&rebuilt), (1, 0));
        let calls = history.repositories().calls();
        assert!(!calls.contains(&"line"), "{calls:?}");
    }

    #[test]
    fn a_missing_history_leaves_the_index_as_it_was() {
        let history = History::of(&[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &post("two", "Hi\n"))],
        ]);
        history.repositories().fail(
            "line",
            GitError::Damaged {
                reason: "commit abc is missing".to_owned(),
            },
        );
        let store = FakeIndexStore::default();
        let refused = history.rebuild(SITE, &store).unwrap_err();
        assert!(matches!(refused, RebuildError::Git(_)));
        assert!(
            refused
                .to_string()
                .contains("permalinks.automatic_redirects"),
            "{refused}"
        );
        assert_eq!(store.commits(), 0);
    }

    #[test]
    fn a_redirect_that_cannot_be_written_fails_the_rebuild() {
        let history = History::of(&[
            &[("site.toml", SITE), (HELLO, &post("one", "Hi\n"))],
            &[(HELLO, &post("two", "Hi\n"))],
        ]);
        let store = FakeIndexStore::default().failing_put_redirect();
        let failed = history.rebuild(SITE, &store).unwrap_err();
        assert!(matches!(failed, RebuildError::Index(_)), "{failed}");
        assert_eq!(store.commits(), 0);
    }
}
