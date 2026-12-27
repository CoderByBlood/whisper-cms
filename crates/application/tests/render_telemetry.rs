//! What rendering an item records: its outcome, its kind, and the numbers of its links,
//! pictures, and components, and never
//! a path, an address, or text (specs/016-content-rendering research R12, FR-018).

use application::content::SiteRules;
use application::visibility::render_content;
use domain::address::Permalinks;
use domain::content::{ContentId, ContentKind, ContentPath};
use testkit::components::of_plugins;
use testkit::fakes::{FakeIndexStore, FakeMarkup};
use testkit::resolution::generated_site;

#[test]
fn a_rendering_records_its_outcome_kind_and_links_only() {
    let (mut build, mut items, terms) = generated_site(Permalinks::default(), &[]);
    let id = |kind, path| ContentId::new(kind, ContentPath::new(path).unwrap());
    let about = id(ContentKind::Page, "about");
    let deep = id(ContentKind::Page, "about/team");
    for item in &mut items {
        if item.item.id() == about {
            "# Secret plans\n[words](../posts/2026/hello.md)\n[words](/private/)\n![words](../../media/private.jpg)\n\
             <acme-shop-key>words</acme-shop-key>\n"
                .clone_into(&mut item.body);
        } else if item.item.id() == deep {
            item.body = ">".repeat(101);
        }
    }
    let shop = of_plugins(&["acme/shop"]);
    build.components = shop.digest();
    let store = FakeIndexStore::default().with_terms_index(build.clone(), &items, &terms);
    let rules = SiteRules {
        zone: &build.zone,
        taxonomies: &build.taxonomies,
        types: &build.types,
        permalinks: &build.permalinks,
        redirects: testkit::content::default_redirects(),
        base: testkit::content::sample_base(),
        html: testkit::content::default_html(),
        language: None,
        components: &shop,
        library: domain::media::Library::NONE,
        files: domain::discovery::DiscoveryFiles::default(),
        icon: None,
    };
    let recipe = ContentKind::Custom(domain::content::TypeSlug::new("recipes").unwrap());
    for (store, of, outcome, kind, links) in [
        (&store, &about, "rendered", "page", Some("3")),
        (&store, &deep, "too_complex", "page", Some("0")),
        (&store, &id(recipe, "gone"), "not_found", "custom", None),
        (&FakeIndexStore::default(), &about, "no_index", "page", None),
    ] {
        let (_, captured) = testkit::telemetry::capture(|_| {
            let moment = jiff::Timestamp::MAX;
            render_content(store, &FakeMarkup, &build.commit, rules, of, moment)
        });
        let spans: Vec<_> = captured.spans.iter().collect();
        let [span] = spans.as_slice() else {
            panic!("{spans:?}");
        };
        assert_eq!(span.name, "whisper.content.render");
        let field = |name: &str| span.fields.get(name).map(String::as_str);
        assert_eq!(field("outcome"), Some(outcome));
        assert_eq!(field("kind"), Some(kind));
        assert_eq!(field("links"), links);
        let shown = (outcome == "rendered").then_some("1");
        assert_eq!(field("components"), shown);
        assert_eq!(field("pictures"), links.map(|_| shown.unwrap_or("0")));
        let recorded = format!("{:?}{:?}", captured.spans, captured.events);
        for part in [
            "about", "team", "gone", "hello", "ecret", "words", "private", "acme",
        ] {
            assert!(!recorded.contains(part), "`{part}` in {recorded}");
        }
    }
}
