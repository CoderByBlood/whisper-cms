//! Contract tests of `Visitors::render` and `render_content` (specs/016-content-rendering FR-006
//! to FR-009, FR-013, FR-014, SC-003, contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::content::SiteRules;
use application::index::{IndexBuild, IndexError, IndexStore, IndexedItem, IndexedTerm};
use application::markup::Excess;
use application::visibility::{ContentReport, ListError, RenderError, Visitors, render_content};
use domain::address::{FrontPage, Permalinks, RequestPath, Resolution, Target};
use domain::configuration::{BaseAddress, TimeZoneName};
use domain::content::{
    ContentDate, ContentId, ContentItem, ContentKind, ContentPath, Details, Page, Slug, WrittenDate,
};
use domain::html::{Anchor, OutlineEntry, RenderedContent};
use domain::media::{LocalFacts, PictureSize};
use domain::repository::{CommitId, RepositoryPath};
use jiff::Timestamp;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items, sample_permalinks};
use testkit::fakes::{FakeIndexStore, FakeMarkup};
use testkit::resolution::{Site, addressed_items, generated_site, moments};

fn blog() -> BaseAddress {
    BaseAddress::parse("https://example.com/blog/").unwrap()
}

fn id(kind: ContentKind, path: &str) -> ContentId {
    ContentId::new(kind, ContentPath::new(path).unwrap())
}

fn at(text: &str) -> Timestamp {
    let written = WrittenDate::parse(text).unwrap();
    ContentDate::new(written, &TimeZoneName::parse(SAMPLE_ZONE).unwrap())
        .unwrap()
        .instant()
}

/// A site to render items of.
struct Sample {
    build: IndexBuild,
    items: Vec<IndexedItem>,
    terms: Vec<IndexedTerm>,
    base: BaseAddress,
}

impl Sample {
    /// The generated site with the sample posts.
    fn new(base: BaseAddress) -> Self {
        let (build, mut items, terms) = generated_site(Permalinks::default(), &[]);
        let posts = sample_indexed_items()
            .into_iter()
            .filter(|item| matches!(item.item, ContentItem::Post(_)));
        items.extend(posts);
        let items = addressed_items(&build, &items);
        Self {
            build,
            items,
            terms,
            base,
        }
    }

    fn rules(&self) -> SiteRules<'_> {
        SiteRules {
            zone: &self.build.zone,
            taxonomies: &self.build.taxonomies,
            types: &self.build.types,
            permalinks: &self.build.permalinks,
            redirects: testkit::content::default_redirects(),
            base: &self.base,
            html: testkit::content::default_html(),
            language: None,
            components: domain::component::Components::NONE,
            library: domain::media::Library::NONE,
            files: domain::discovery::DiscoveryFiles::default(),
            icon: None,
        }
    }

    fn store(&self) -> FakeIndexStore {
        FakeIndexStore::default().with_terms_index(self.build.clone(), &self.items, &self.terms)
    }

    fn item(&self, id: &ContentId) -> IndexedItem {
        let found = self.items.iter().find(|item| item.item.id() == *id);
        found.unwrap().clone()
    }

    /// The HTML of the item `of` for visitors at `moment`, if its body were `body`.
    fn html(&self, of: &ContentId, body: &str, moment: Timestamp) -> String {
        let index = self.store().open().unwrap();
        let item = IndexedItem {
            body: body.to_owned(),
            ..self.item(of)
        };
        Visitors::new(&index, moment)
            .render(&FakeMarkup, self.rules(), &item)
            .unwrap()
            .unwrap()
            .html
    }

    /// Where each link of every item of the site, to the file of every item and to one that does
    /// not exist, leads at `moment`, compared with the reference model.
    fn compare(&self, moment: Timestamp) -> Result<(), String> {
        let index = self.store().open().unwrap();
        let site = Site {
            build: &self.build,
            items: &self.items,
            terms: &self.terms,
            redirects: &[],
        };
        let gone = id(ContentKind::Page, "no/such/page");
        let targets: Vec<ContentId> = self
            .items
            .iter()
            .map(|item| item.item.id())
            .chain([gone])
            .collect();
        for item in &self.items {
            let from = item.item.id();
            let up = "../".repeat(from.to_string().matches('/').count());
            let links = targets
                .iter()
                .map(|to| format!("[to]({up}{to}#part)\n"))
                .collect::<Vec<_>>();
            let item = IndexedItem {
                body: links.concat(),
                ..item.clone()
            };
            let rendered = Visitors::new(&index, moment)
                .render(&FakeMarkup, self.rules(), &item)
                .unwrap()
                .unwrap();
            for (to, line) in targets.iter().zip(rendered.html.lines()) {
                let expected = if *to == from {
                    Some("#part".to_owned())
                } else {
                    site.link_reference(to, "#part", &self.base, moment)
                };
                let html = expected.as_ref().map_or_else(
                    || "<p>to</p>".to_owned(),
                    |address| format!("<a href=\"{address}\">to</a>"),
                );
                if line != html {
                    return Err(format!("{from} to {to} at {moment}: {line}, not {html}"));
                }
                // And a visitor following it finds the item.
                let Some(address) = expected.filter(|address| address.starts_with('/')) else {
                    continue;
                };
                let request = RequestPath::parse(&address, &self.base).unwrap();
                let found = site.resolve(&request, moment);
                let named = matches!(&found, Resolution::Found { target, .. }
                    if target.target == Target::Item(to.clone()));
                if !named {
                    return Err(format!("{address} at {moment} names {found:?}, not {to}"));
                }
            }
        }
        Ok(())
    }
}

#[test]
fn a_link_to_a_file_leads_to_its_item_s_present_address() {
    let mut sample = Sample::new(blog());
    let hello = id(ContentKind::Post, "2026/hello");
    let body = "[us](../../pages/about.md#team)\n[us](../../pages/about.md?x=1)\n";
    let moment = at("2027-06-01");
    assert_eq!(
        sample.html(&hello, body, moment),
        "<a href=\"/blog/about/#team\">us</a>\n<a href=\"/blog/about/?x=1\">us</a>\n"
    );
    // Its slug changes, and the post does not.
    for item in &mut sample.items {
        if item.item.id() == id(ContentKind::Page, "about") {
            let details = Details {
                slug: Slug::new("über-uns").unwrap(),
                ..item.item.details().clone()
            };
            let path = item.item.id().path().clone();
            item.item =
                ContentItem::Page(Page::new(ContentKind::Page, path, details, None).unwrap());
        }
    }
    sample.items = addressed_items(&sample.build, &sample.items);
    assert_eq!(
        sample.html(&hello, "[us](../../pages/about.md#team)\n", moment),
        "<a href=\"/blog/%C3%BCber-uns/#team\">us</a>\n"
    );
}

#[test]
fn a_link_to_a_hidden_item_is_shown_as_one_to_nothing() {
    let sample = Sample::new(blog());
    let about = id(ContentKind::Page, "about");
    let hidden = "[it](../posts/2026/hello.md)\n";
    // The post is seen from its date on.
    let visible_from = at("2026-12-17T09:30:00.5+05:45");
    let before = visible_from.checked_sub(jiff::SignedDuration::from_nanos(1));
    assert_eq!(sample.html(&about, hidden, before.unwrap()), "<p>it</p>\n");
    assert_eq!(
        sample.html(&about, hidden, visible_from),
        "<a href=\"/blog/2026/12/17/hello-world/\">it</a>\n"
    );
    for nothing in [
        "[it](../posts/gone.md)\n",
        "[it](../posts/draft.md)\n",
        "[it](../other/gone.md)\n",
        "[it](../taxonomies/tags.md)\n",
        "[it](javascript:alert)\n",
        "[it](../../secrets.md)\n",
        "![it](../../content/pages/about.md)\n",
    ] {
        assert_eq!(
            sample.html(&about, nothing, Timestamp::MAX),
            "<p>it</p>\n",
            "{nothing}"
        );
    }
}

#[test]
fn media_and_addresses_are_written_for_the_site() {
    let body = "![A soup](../../../media/2026/soup one.jpg)\n\
        [a](../../../media/menu.pdf#page=2)\n\
        [a](/blog/anything/)\n\
        [a](https://example.com/)\n\
        [a](#top)\n\
        [a](hello.md#top)\n";
    let hello = id(ContentKind::Post, "2026/hello");
    for (base, prefix) in [(blog(), "/blog/"), (Sample::plain(), "/")] {
        assert_eq!(
            Sample::new(base).html(&hello, body, Timestamp::MIN),
            format!(
                "<img src=\"{prefix}media/2026/soup%20one.jpg\" alt=\"A soup\">\n\
                 <a href=\"{prefix}media/menu.pdf#page=2\">a</a>\n\
                 <a href=\"/blog/anything/\">a</a>\n\
                 <a href=\"https://example.com/\">a</a>\n\
                 <a href=\"#top\">a</a>\n\
                 <a href=\"#top\">a</a>\n"
            )
        );
    }
}

impl Sample {
    /// A base address without a path.
    fn plain() -> BaseAddress {
        testkit::content::sample_base().clone()
    }
}

#[test]
fn every_link_of_the_sample_site_leads_where_the_model_says() {
    for (name, permalinks) in sample_permalinks() {
        let (build, items, terms) = generated_site(permalinks, &[]);
        let sample = Sample {
            build,
            items,
            terms,
            base: blog(),
        };
        for moment in moments(&sample.items, 4) {
            assert_eq!(sample.compare(moment), Ok(()), "{name}");
        }
    }
}

#[test]
fn every_link_to_the_front_page_leads_where_the_model_says() {
    let (_, items, _) = generated_site(Permalinks::default(), &[]);
    let pages = items
        .iter()
        .filter(|item| item.item.kind() == ContentKind::Page);
    let mut fronts = 0;
    for page in pages {
        let front = FrontPage::new(page.item.id().path().clone(), None);
        let permalinks = Permalinks {
            front,
            ..Permalinks::default()
        };
        let (build, items, terms) = generated_site(permalinks, &[]);
        let sample = Sample {
            build,
            items,
            terms,
            base: blog(),
        };
        for moment in moments(&sample.items, 4) {
            assert_eq!(sample.compare(moment), Ok(()), "{:?}", page.item.id());
        }
        fronts += 1;
    }
    assert!(fronts > 0);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(8))]

    #[test]
    fn every_link_of_a_generated_site_leads_where_the_model_says(
        structure in 0_usize..5,
        path in proptest::bool::ANY,
        posts in proptest::collection::vec(
            (0_u8..4, -48_i16..48, proptest::bool::ANY, proptest::num::u8::ANY),
            0..6,
        ),
    ) {
        let all = sample_permalinks();
        let (_, permalinks) = all.get(structure % all.len()).unwrap().clone();
        let (build, items, terms) = generated_site(permalinks, &posts);
        let base = if path { blog() } else { Sample::plain() };
        let sample = Sample { build, items, terms, base };
        for moment in moments(&sample.items, 2) {
            proptest::prop_assert_eq!(sample.compare(moment), Ok(()));
        }
    }
}

#[test]
fn a_damaged_index_is_no_answer() {
    let sample = Sample::new(blog());
    let hello = id(ContentKind::Post, "2026/hello");
    let item = IndexedItem {
        body: "[us](../../pages/about.md)\n[a](#x)\n".to_owned(),
        ..sample.item(&hello)
    };
    let store = sample.store().failing_get(id(ContentKind::Page, "about"));
    let index = store.open().unwrap();
    let rendered = Visitors::new(&index, Timestamp::MAX).render(&FakeMarkup, sample.rules(), &item);
    assert!(
        matches!(rendered, Err(IndexError::Damaged { .. })),
        "{rendered:?}"
    );
}

// US5: one item on its own.

fn render(
    sample: &Sample,
    store: &FakeIndexStore,
    of: &ContentId,
) -> Result<ContentReport, RenderError> {
    render_content(
        store,
        &FakeMarkup,
        &sample.build.commit,
        sample.rules(),
        of,
        at("2027-06-01"),
    )
}

/// The sample site, the body of its item `of` being `body`.
fn with_body(of: &ContentId, body: &str) -> Sample {
    let mut sample = Sample::new(Sample::plain());
    for item in &mut sample.items {
        if item.item.id() == *of {
            body.clone_into(&mut item.body);
        }
    }
    sample
}

#[test]
fn an_item_is_rendered_with_its_outline_whether_or_not_visitors_see_it() {
    for of in [
        id(ContentKind::Page, "about"),
        id(ContentKind::Post, "draft"),
    ] {
        let sample = with_body(&of, "## Team\n[a](#team)\n");
        let expected = ContentReport {
            commit: sample.build.commit.clone(),
            moment: at("2027-06-01"),
            id: of.clone(),
            rendered: RenderedContent {
                html: "<h2 id=\"team\">Team</h2>\n<a href=\"#team\">a</a>\n".to_owned(),
                outline: vec![OutlineEntry {
                    level: 2,
                    text: "Team".to_owned(),
                    anchor: Anchor::of("Team"),
                }],
                uses: Vec::new(),
            },
        };
        let store = sample.store();
        assert_eq!(render(&sample, &store, &of), Ok(expected.clone()));
        assert_eq!(render(&sample, &store, &of), Ok(expected), "once more");
    }
}

#[test]
fn an_item_that_does_not_exist_or_is_over_a_limit_is_refused() {
    let about = id(ContentKind::Page, "about");
    let sample = with_body(&about, &">".repeat(101));
    let refused = render(&sample, &sample.store(), &about).unwrap_err();
    assert_eq!(refused, RenderError::TooComplex(Excess::Nesting));
    assert_eq!(refused.kind(), "too_complex");
    assert!(refused.to_string().contains("more than 100 elements"));
    let gone = id(ContentKind::Page, "gone");
    let refused = render(&sample, &sample.store(), &gone).unwrap_err();
    assert_eq!(refused, RenderError::NotFound);
    assert_eq!(refused.kind(), "not_found");
    assert!(!refused.to_string().contains("gone"));
}

#[test]
fn an_index_that_is_not_of_the_site_is_refused() {
    let about = id(ContentKind::Page, "about");
    let sample = Sample::new(Sample::plain());
    for (store, kind) in [
        (FakeIndexStore::default(), "no_index"),
        (sample.store().damaged(), "damaged_index"),
        (sample.store().failing_get(about.clone()), "damaged_index"),
    ] {
        assert_eq!(render(&sample, &store, &about).unwrap_err().kind(), kind);
    }
    let store = sample.store();
    let other = CommitId::from_bytes([9; 20]);
    let refused = |commit: &CommitId, rules| {
        render_content(&store, &FakeMarkup, commit, rules, &about, Timestamp::MAX).unwrap_err()
    };
    assert_eq!(refused(&other, sample.rules()).kind(), "other_commit");
    let zone = TimeZoneName::utc();
    let rules = SiteRules {
        zone: &zone,
        ..sample.rules()
    };
    let commit = &sample.build.commit;
    assert_eq!(refused(commit, rules).kind(), "other_time_zone");
    let types = domain::content::ContentTypes::default();
    let rules = SiteRules {
        types: &types,
        ..sample.rules()
    };
    assert_eq!(
        refused(commit, rules),
        RenderError::List(ListError::OtherConfiguration)
    );
}

/// specs/037-media-references: the width and the height of a picture of the site are those that the index has.
#[test]
fn a_picture_has_its_size() {
    let sample = Sample::new(Sample::plain());
    let index = sample.store().open().unwrap();
    let hello = id(ContentKind::Post, "2026/hello");
    let html = |pixels| {
        let facts = LocalFacts {
            path: RepositoryPath::new("media/cup.png").unwrap(),
            bytes: 9,
            pixels,
        };
        let item = IndexedItem {
            body: "![A cup](../../../media/cup.png)\n".to_owned(),
            media: vec![facts],
            ..sample.item(&hello)
        };
        let visitors = Visitors::new(&index, at("2027-06-01"));
        let rendered = visitors.render(&FakeMarkup, sample.rules(), &item);
        rendered.unwrap().unwrap().html
    };
    let sized = html(PictureSize::new(800, 600));
    assert!(sized.contains("width=\"800\" height=\"600\""), "{sized}");
    let unknown = html(None);
    assert!(!unknown.contains("width"), "{unknown}");
}
