//! A served site of the generated items, with fakes for the rest.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use application::discovery::ServedDiscovery;
use application::extensions::RequestFacts;
use application::index::{IndexBuild, IndexStore, IndexedItem, IndexedTerm};
use application::policy::default_roles;
use application::proposals::BeforePage;
use application::serving::{
    AboutSite, Answer, AnswerError, Answers as _, ServedSite, ServedState, Settled,
};
use application::themes::{BuiltInPages, Themes};
use domain::address::Permalinks;
use domain::configuration::{BaseAddress, EnvironmentName, Fingerprint, SiteConfiguration};
use domain::content::{ContentId, ContentItem, ContentKind, ContentPath};
use domain::policy::{AdminIdentity, DisplayName, IdentityName, PolicySet, RoleName};
use domain::redirect::StoredRedirect;
use jiff::Timestamp;
use testkit::content::{GeneratedPost, sample_indexed_items};
use testkit::fakes::{
    FakeExtensionStates, FakeIndex, FakeIndexStore, FakeMarkup, FakeMetrics, FakeRenderedItems,
    FakeSandbox, FakeSiteFiles, FakeTemplates,
};
use testkit::fakes::{FakePlaces, served_commit};
use testkit::resolution::{Site, addressed_items, generated_redirects, generated_site};

use crate::history::{SITE, settings};
use crate::nth::Nth;

/// The base address with a path.
pub const BLOG: &str = "https://example.com/blog/";

pub type Served = ServedSite<
    Nth<FakeIndex>,
    FakeSiteFiles,
    FakeRenderedItems,
    FakeMarkup,
    &'static FakeMetrics,
    FakeSandbox,
    FakeExtensionStates,
    FakeTemplates,
    FakeIndexStore,
    FakePlaces,
>;

/// A policy with nothing but an administrator.
fn administered() -> PolicySet {
    let role = RoleName::new("administrator").unwrap();
    let admin = AdminIdentity::new(
        IdentityName::new("ana").unwrap(),
        DisplayName::new("Ana").unwrap(),
        [role].into(),
        false,
    );
    let (systems, extensions) = (BTreeMap::new(), BTreeMap::new());
    PolicySet::new(
        default_roles(),
        vec![admin],
        systems,
        extensions,
        Vec::new(),
    )
    .unwrap()
}

/// What shows `served`, which nobody else has yet, to be changed.
pub fn themes(served: &mut Served) -> &mut Themes<FakeSandbox, FakeExtensionStates, FakeTemplates> {
    Arc::get_mut(&mut served.themes).unwrap()
}

/// The built-in pages, which say what they are.
pub const SOURCES: [(&str, &str); 6] = [
    ("item", "built-in item"),
    ("listing", "built-in listing"),
    ("search", "built-in search"),
    ("not-found", "built-in not found"),
    ("feed.rss.xml", "built-in rss"),
    ("feed.atom.xml", "built-in atom"),
];

/// What the sitemap of a served site is made for.
pub fn sitemap_key() -> Fingerprint {
    Fingerprint::of(b"the site")
}

/// The site of `settings`, from the index of `store`, without a theme. The built-in pages say what
/// they are.
pub fn serve(store: &FakeIndexStore, settings: SiteConfiguration) -> Served {
    let engine = FakeTemplates::default();
    let served = settings.clone();
    let environment = EnvironmentName::new("production").unwrap();
    let of = |bytes: &[u8]| Fingerprint::of(bytes);
    let settled = Settled {
        configuration: of(b"configuration"),
        policy: administered().fingerprint(&[]),
        extensions: of(b"extensions"),
    };
    ServedSite {
        index: Nth::never(store.open().unwrap()),
        site: settings,
        components: domain::component::Components::default(),
        library: domain::media::Library::default(),
        about: AboutSite::default(),
        files: FakeSiteFiles::default(),
        rendered: FakeRenderedItems::new(1 << 20),
        markup: FakeMarkup,
        metrics: Box::leak(Box::default()),
        places: Arc::new(FakePlaces::one()),
        themes: Arc::new(Themes {
            sandbox: FakeSandbox::default(),
            states: FakeExtensionStates::default(),
            built_in: BuiltInPages::compile(&engine, &SOURCES),
            engine,
            active: None,
            began: Instant::now(),
        }),
        discovery: ServedDiscovery::new(store.clone(), sitemap_key(), (&served, &[]), &environment),
        state: ServedState::new(environment, settled, (served_commit(), &of(b"content"))),
        since: Timestamp::UNIX_EPOCH,
    }
}

/// What a site is served from.
pub struct Sample {
    base: BaseAddress,
    pub build: IndexBuild,
    pub items: Vec<IndexedItem>,
    pub terms: Vec<IndexedTerm>,
    pub redirects: Vec<StoredRedirect>,
}

impl Sample {
    /// The generated site at `base` with the sample posts and `posts`, and redirects to everything it
    /// stores.
    pub fn new(base: &str, posts: &[GeneratedPost]) -> Self {
        let base = BaseAddress::parse(base).unwrap();
        let (mut build, mut items, terms) = generated_site(Permalinks::default(), posts);
        build.redirects = testkit::content::default_redirects().digest(&base);
        let samples = sample_indexed_items().into_iter();
        items.extend(samples.filter(|item| matches!(item.item, ContentItem::Post(_))));
        let items = addressed_items(&build, &items);
        let site = Site {
            build: &build,
            items: &items,
            terms: &terms,
            redirects: &[],
        };
        let redirects = generated_redirects(&site.stored());
        Self {
            base,
            build,
            items,
            terms,
            redirects,
        }
    }

    /// The same site, with `body` in the item `id`.
    pub fn with_body(mut self, id: &ContentId, body: &str) -> Self {
        for item in &mut self.items {
            if item.item.id() == *id {
                body.clone_into(&mut item.body);
            }
        }
        self
    }

    pub fn store(&self) -> FakeIndexStore {
        FakeIndexStore::default()
            .with_terms_index(self.build.clone(), &self.items, &self.terms)
            .with_redirects(&self.redirects)
    }

    /// The site, from the index of `store`.
    pub fn served_from(&self, store: &FakeIndexStore) -> Served {
        let text = SITE
            .replace("https://example.com/", self.base.as_str())
            .replace("UTC", self.build.zone.as_str());
        let site = settings(&text)
            .with_taxonomies(self.build.taxonomies.clone())
            .with_content_types(self.build.types.clone())
            .unwrap();
        serve(store, site)
    }

    pub fn served(&self) -> Served {
        self.served_from(&self.store())
    }
}

pub fn id(kind: ContentKind, path: &str) -> ContentId {
    ContentId::new(kind, ContentPath::new(path).unwrap())
}

/// What `served` answers to `request`, a path and perhaps `?` and a query.
pub fn ask(served: &Served, request: &str, moment: Timestamp) -> Result<Answer, AnswerError> {
    let (path, query) = request
        .split_once('?')
        .map_or((request, None), |(path, query)| (path, Some(query)));
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: query.map(str::to_owned),
        headers: Vec::new(),
    };
    let finding = served.find(path, query, moment)?;
    served.answer(finding, &BeforePage::default(), asked, moment)
}
