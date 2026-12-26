//! Contract tests of the template hierarchy (specs/032-default-theme contracts/host-interface.md, *Names*,
//! research R5, R6).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use domain::address::{ArchiveDate, Target};
use domain::content::{
    ContentId, ContentKind, ContentPath, Slug, TaxonomySlug, TermId, TermPath, TypeSlug,
};
use domain::extension::ShownText;
use domain::feed::{Feed, FeedFormat, FeedOf};
use domain::policy::IdentityName;
use domain::template::TemplateName;
use domain::theme::hierarchy::{Step, names, never};
use domain::theme::{Offer, OfferedFor, Offers};
use proptest::prelude::*;

fn all(step: &Step) -> Vec<String> {
    names(step).iter().map(ToString::to_string).collect()
}

fn item(kind: ContentKind, slug: &str) -> Step {
    Step::item(kind, Slug::new(slug).unwrap())
}

fn custom(slug: &str) -> ContentKind {
    ContentKind::Custom(TypeSlug::new(slug).unwrap())
}

fn of(target: &Target) -> Step {
    Step::of(Some(target)).unwrap()
}

fn term(taxonomy: &str, path: &str) -> Step {
    let taxonomy = TaxonomySlug::new(taxonomy).unwrap();
    of(&Target::Term(TermId::new(
        taxonomy,
        TermPath::new(path).unwrap(),
    )))
}

fn author(name: &str) -> Step {
    let name = IdentityName::new(name).unwrap();
    of(&Target::Author {
        kind: ContentKind::Post,
        name,
    })
}

fn template(name: &str) -> TemplateName {
    TemplateName::new(name).unwrap()
}

#[test]
fn every_page_has_the_names_of_the_table() {
    let date = Target::Date {
        kind: ContentKind::Post,
        date: ArchiveDate::new(2026, Some(12), None).unwrap(),
    };
    let posts = of(&Target::Listing(ContentKind::Post));
    let rows: [(Step, &[&str]); 14] = [
        (
            item(ContentKind::Page, "hi").at_front(true),
            &["front-page", "page-hi", "page", "singular", "index"],
        ),
        (
            posts.clone().at_front(true),
            &["front-page", "home", "index"],
        ),
        (posts, &["home", "index"]),
        (
            item(ContentKind::Post, "hi"),
            &[
                "single-post-hi",
                "single-post",
                "single",
                "singular",
                "index",
            ],
        ),
        (
            item(custom("recipes"), "hi"),
            &[
                "single-recipes-hi",
                "single-recipes",
                "single",
                "singular",
                "index",
            ],
        ),
        (
            item(ContentKind::Page, "hi"),
            &["page-hi", "page", "singular", "index"],
        ),
        (
            term("categories", "news"),
            &["category-news", "category", "archive", "index"],
        ),
        (
            term("tags", "news"),
            &["tag-news", "tag", "archive", "index"],
        ),
        (
            term("genres", "news"),
            &[
                "taxonomy-genres-news",
                "taxonomy-genres",
                "taxonomy",
                "archive",
                "index",
            ],
        ),
        (author("ana"), &["author-ana", "author", "archive", "index"]),
        (of(&date), &["date", "archive", "index"]),
        (
            of(&Target::Listing(custom("recipes"))),
            &["archive-recipes", "archive", "index"],
        ),
        (of(&Target::Search), &["search", "index"]),
        (Step::of(None).unwrap(), &["404", "index"]),
    ];
    for (step, expected) in rows {
        assert_eq!(all(&step), expected);
    }
}

#[test]
fn a_feed_has_no_step_and_an_item_needs_its_slug() {
    let id = ContentId::new(ContentKind::Post, ContentPath::new("hi").unwrap());
    assert_eq!(Step::of(Some(&Target::Item(id))), None);
    let feed = Feed {
        of: FeedOf::Posts,
        format: FeedFormat::Rss,
    };
    assert_eq!(Step::of(Some(&Target::Feed(feed))), None);
}

#[test]
fn a_term_below_others_has_its_whole_path_first() {
    assert_eq!(
        all(&term("categories", "guides/boats")),
        [
            "category-guides/boats",
            "category-boats",
            "category",
            "archive",
            "index"
        ]
    );
    assert_eq!(all(&term("tags", "a/b"))[..2], ["tag-a/b", "tag-b"]);
    let genre = all(&term("genres", "a/b"));
    assert_eq!(
        genre[..3],
        [
            "taxonomy-genres-a/b",
            "taxonomy-genres-b",
            "taxonomy-genres"
        ]
    );
}

#[test]
fn slugs_in_other_scripts_are_written_as_domain_names_write_them() {
    assert_eq!(
        all(&item(ContentKind::Page, "münchen"))[0],
        "page-xn--mnchen-3ya"
    );
    let below = all(&term("categories", "reisen/münchen"));
    assert_eq!(
        below[..2],
        ["category-reisen/xn--mnchen-3ya", "category-xn--mnchen-3ya"]
    );
}

#[test]
fn names_that_no_template_can_have_are_not_tried() {
    let seven = all(&term("categories", "a/b/c/d/e/f/g"));
    assert_eq!(seven[..2], ["category-a/b/c/d/e/f/g", "category-g"]);
    assert_eq!(all(&term("categories", "a/b/c/d/e/f/g/h"))[0], "category-h");
    // A hundred letters of another script take more bytes than the name of a file may have.
    let long: String = ('\u{4e00}'..).take(100).collect();
    assert_eq!(all(&item(ContentKind::Post, &long))[0], "single-post");
    // A folder that Windows keeps for a device.
    assert_eq!(all(&term("tags", "a/con"))[0], "tag-con");
    // The name of an author that would be that of a template of XML.
    assert_eq!(all(&author("ana.xml"))[0], "author");
}

#[test]
fn a_name_that_is_a_word_of_the_hierarchy_fits_only_names_made_for_it() {
    assert_eq!(
        all(&term("categories", "archive"))[..2],
        ["category-archive", "category"]
    );
    assert_eq!(all(&author("index"))[..2], ["author-index", "author"]);
    assert_eq!(
        all(&item(ContentKind::Page, "404"))[..2],
        ["page-404", "page"]
    );
}

#[test]
fn two_items_whose_names_meet_share_a_template() {
    let one = all(&item(custom("a"), "b-c"));
    assert_eq!(one[0], all(&item(custom("a-b"), "c"))[0]);
}

#[test]
fn an_offered_template_comes_first_but_after_that_of_the_front_page() {
    let step = item(ContentKind::Page, "hi").with_offered(Some(template("wide")));
    assert_eq!(all(&step)[..2], ["wide", "page-hi"]);
    assert_eq!(
        all(&step.at_front(true))[..3],
        ["front-page", "wide", "page-hi"]
    );
    let twice = item(ContentKind::Page, "hi").with_offered(Some(template("page")));
    assert_eq!(all(&twice), ["page", "page-hi", "singular", "index"]);
}

#[test]
fn only_an_item_can_have_an_offered_template() {
    let wide = Offer::new(ShownText::new("Wide", 20).unwrap(), [OfferedFor::Page]).unwrap();
    let offers = Offers::new([(template("wide"), wide)].into()).unwrap();
    let first =
        |step: Step| all(&step.with_offered(Some(template("wide"))).within(&offers))[0].clone();
    assert_eq!(first(item(ContentKind::Page, "hi")), "wide");
    assert_eq!(first(item(ContentKind::Post, "hi")), "single-post-hi");
    assert_eq!(first(author("ana")), "author-ana");
}

#[test]
fn the_reason_never_has_the_slug_or_name_of_what_is_shown() {
    let step = item(ContentKind::Page, "hi").with_offered(Some(template("wide")));
    let rows = [
        (step.clone(), "wide", "offered"),
        (step.clone(), "page-hi", "named"),
        (step, "page", "page"),
        (author("ana"), "author-ana", "named"),
        (author("ana"), "author", "author"),
        (term("tags", "a/b"), "tag-a/b", "named"),
        (term("tags", "a/b"), "tag-b", "named"),
        (term("tags", "a/b"), "tag", "tag"),
        (Step::of(None).unwrap(), "404", "404"),
    ];
    for (step, name, reason) in rows {
        assert_eq!(step.reason(&template(name)), reason);
    }
}

proptest! {
    #[test]
    fn names_are_those_of_pages_without_repeats_and_always_the_same(
        text in "\\PC{1,40}", taxonomy in 0..3_usize, front: bool, depth in 1..11_usize,
    ) {
        prop_assume!(Slug::suggest(&text).is_some());
        let slug = Slug::suggest(&text).unwrap();
        let path = vec![slug.as_str(); depth].join("/");
        let taxonomy = ["categories", "tags", "genres"][taxonomy];
        for step in [item(ContentKind::Post, slug.as_str()), item(custom("x"), slug.as_str()), term(taxonomy, &path)] {
            let step = step.at_front(front);
            let given = names(&step);
            prop_assert_eq!(&given, &names(&step));
            prop_assert_eq!(given.last().map(TemplateName::as_str), Some("index"));
            for (at, name) in given.iter().enumerate() {
                prop_assert!(name.file().starts_with("templates/") && !name.is_xml());
                prop_assert!(!name.as_str().split('/').any(|part| part.is_empty() || part.starts_with('.')));
                prop_assert!(!given[..at].contains(name));
            }
        }
    }
}

/// What the check says of the template `name`: the closest that can be tried, if it never is.
fn closest(name: &str) -> Option<String> {
    never(&template(name)).map(|never| never.closest().to_string())
}

#[test]
fn a_name_that_looks_like_a_step_and_never_fits_is_told_with_the_closest() {
    for (name, expected) in [
        // Letters and signs that no slug has.
        ("category-Boats", "category-boats"),
        ("category-guides/My_Boats", "category-guides/my-boats"),
        ("page-about.us", "page-about-us"),
        ("tag-one--two", "tag-one-two"),
        ("author-Ana", "author-ana"),
        ("single-post-Hello", "single-post-hello"),
        ("single-Recipes", "single-recipes"),
        ("taxonomy-topics-Sea", "taxonomy-topics-sea"),
        ("Home", "home"),
        ("INDEX", "index"),
        // Nothing after the hyphen, or what can never follow.
        ("single-", "single"),
        ("category-", "category"),
        ("tag-a/b", "tag"),
        ("archive-pages", "archive"),
        ("taxonomy-tags", "taxonomy"),
        ("taxonomy-topics/sea", "taxonomy"),
        ("date-2026", "date"),
        ("date-2026-12", "date"),
        ("category-xn--", "category-xn"),
        // A spelling mistake in the first part.
        ("categry-news", "category-news"),
        ("categroy", "category"),
        ("serach", "search"),
        ("tags-wood", "tag-wood"),
        ("pgae-about", "page-about"),
        ("archives", "archive"),
        ("frontpage", "front-page"),
        ("front-pgae", "front-page"),
        ("singlular", "singular"),
        ("40", "404"),
        ("taxonmy-topics-Sea", "taxonomy-topics-sea"),
    ] {
        assert_eq!(closest(name).as_deref(), Some(expected), "{name}");
    }
}

#[test]
fn a_name_that_can_be_tried_or_is_of_something_else_is_left_alone() {
    for name in [
        "front-page",
        "404",
        "single-post",
        "single-post-hello",
        "single-recipes-soup",
        "single-a-b-c",
        "page-xn--ber-goa",
        "category-guides/boats",
        "taxonomy-topics",
        "taxonomy-topics-sea/salt",
        "author-ana_b.c",
        "archive-recipes",
        // Names that a handler gives itself, and parts of pages.
        "layout",
        "landing",
        "simple",
        "tab",
        "data",
        "home-hero",
        "search-results",
        "index-2",
        "date-line",
        "parts/Page",
        "search/form",
        "parts/categry-news",
        "feed.xml",
        "category-Boats.xml",
    ] {
        assert_eq!(closest(name), None, "{name}");
    }
}
