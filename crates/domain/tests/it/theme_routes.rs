//! Contract tests of page kinds and routes (specs/025-theme-runtime data-model.md, research R2, R3).

use domain::address::{Address, ArchiveDate, RequestPath, Target};
use domain::configuration::BaseAddress;
use domain::content::{
    ContentId, ContentKind, ContentPath, TaxonomySlug, TermId, TermPath, TypeSlug,
};
use domain::feed::FeedFormat;
use domain::policy::IdentityName;
use domain::theme::{
    PageKind, Route, RouteMethod, RoutePattern, RouteProblem, RouteTarget, Routes, RoutesProblem,
};
use proptest::prelude::*;

fn route(text: &str) -> Route {
    Route::parse(text).unwrap_or(Route::get(RouteTarget::Fallback))
}

fn routes(texts: &[&str]) -> Result<Routes, Vec<RoutesProblem>> {
    Routes::new(texts.iter().map(|text| route(text)).collect())
}

fn asked(path: &str) -> Option<RequestPath> {
    let base = BaseAddress::parse("https://example.com/").ok()?;
    RequestPath::parse(path, &base).ok()
}

#[test]
fn every_target_has_its_page_kind() {
    let recipes = TypeSlug::new("recipes").unwrap();
    let item = |kind| Target::Item(ContentId::new(kind, ContentPath::new("one").unwrap()));
    let date = ArchiveDate::new(2026, None, None).unwrap();
    let term = TermId::new(TaxonomySlug::tags(), TermPath::new("boats").unwrap());
    let cases = [
        (item(ContentKind::Post), PageKind::Post, "post"),
        (item(ContentKind::Page), PageKind::Page, "page"),
        (
            item(ContentKind::Custom(recipes)),
            PageKind::Item(recipes),
            "item:recipes",
        ),
        (Target::Listing(ContentKind::Post), PageKind::Home, "home"),
        (Target::Listing(ContentKind::Page), PageKind::Home, "home"),
        (
            Target::Listing(ContentKind::Custom(recipes)),
            PageKind::Listing(recipes),
            "listing:recipes",
        ),
        (
            Target::Term(term),
            PageKind::Archive(TaxonomySlug::tags()),
            "archive:tags",
        ),
        (
            Target::Date {
                kind: ContentKind::Post,
                date,
            },
            PageKind::DateArchive,
            "date-archive",
        ),
        (
            Target::Author {
                kind: ContentKind::Post,
                name: IdentityName::new("ana").unwrap(),
            },
            PageKind::AuthorArchive,
            "author-archive",
        ),
        (Target::Search, PageKind::Search, "search"),
    ];
    for (target, kind, written) in cases {
        assert_eq!(PageKind::of(Some(&target)), kind);
        assert_eq!(kind.to_string(), written);
        assert_eq!(kind.status(), 200);
        assert_eq!(kind.is_item(), matches!(target, Target::Item(_)));
        assert_eq!(
            route(&format!("GET {written}")).target,
            RouteTarget::Kind(kind)
        );
    }
    assert_eq!(PageKind::of(None), PageKind::NotFound);
    assert_eq!(PageKind::NotFound.to_string(), "not-found");
    assert_eq!(PageKind::NotFound.status(), 404);
    assert!(!PageKind::NotFound.is_item());
}

#[test]
fn a_route_is_written_as_it_is_read() {
    for text in [
        "GET home",
        "GET not-found",
        "GET fallback",
        "GET /projects/",
        "GET /projects/{name}/",
        "GET /Café/{a}/{b_2}/",
        "GET feed",
        "GET feed:rss",
        "GET feed:atom",
        "GET feed:rss /podcast/",
        "GET feed:atom /news/{name}/",
    ] {
        assert_eq!(
            Route::parse(text).map(|one| one.to_string()),
            Ok(text.to_owned())
        );
    }
    assert_eq!(RouteMethod::default(), RouteMethod::Get);
}

#[test]
fn a_route_that_is_not_written_so_is_refused() {
    for text in ["", "post", "GET", "GET ", "GET  post"] {
        assert!(
            matches!(
                Route::parse(text),
                Err(RouteProblem::Syntax { .. } | RouteProblem::Kind)
            ),
            "{text}"
        );
    }
    for text in ["POST post", "HEAD post", "get post", "PUT /a/"] {
        assert_eq!(Route::parse(text), Err(RouteProblem::Method), "{text}");
    }
    for text in [
        "GET posts",
        "GET Post",
        "GET item",
        "GET item:",
        "GET item:Recipes",
        "GET item:posts",
        "GET listing:pages",
        "GET archive:",
        "GET archive:A b",
        "GET archives:tags",
        "GET feeds",
        "GET feed:",
        "GET feed:json",
        "GET feed:RSS",
        "GET feed: /podcast/",
        "GET feed /podcast/",
    ] {
        assert_eq!(Route::parse(text), Err(RouteProblem::Kind), "{text}");
    }
    for text in [
        "GET /",
        "GET //",
        "GET /a",
        "GET /a//b/",
        "GET /../",
        "GET /a b/",
        "GET /a%20b/",
        "GET /a?b/",
        "GET /{}/",
        "GET /{1a}/",
        "GET /{Name}/",
        "GET /{na-me}/",
        "GET /a{name}/",
        "GET /{name}b/",
        "GET /{x}/{x}/",
        "GET /1/2/3/4/5/6/7/8/9/",
        "GET /{aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa}/",
        "GET feed:rss podcast",
        "GET feed:rss  /podcast/",
        "GET feed:rss /podcast",
    ] {
        assert!(
            matches!(Route::parse(text), Err(RouteProblem::Syntax { .. })),
            "{text}"
        );
    }
    for text in [
        "GET feed:rss /assets/",
        "GET /assets/",
        "GET /Assets/{x}/",
        "GET /_whisper/x/",
    ] {
        assert_eq!(Route::parse(text), Err(RouteProblem::Reserved), "{text}");
    }
    assert!(Route::parse("GET /1/2/3/4/5/6/7/8/").is_ok());
    assert!(Route::parse("GET /{aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa}/").is_ok());
}

#[test]
fn an_address_matches_as_addresses_of_content_do_and_gives_its_names() {
    let pattern = RoutePattern::parse("/Projects/{name}/edit/").unwrap();
    let matched = pattern
        .matches(&asked("/projects/caf%C3%A9/EDIT").unwrap())
        .unwrap();
    assert_eq!(
        matched.segments.get("name").map(String::as_str),
        Some("café")
    );
    assert_eq!(
        matched.address,
        Address::new(["Projects", "café", "edit"]).unwrap()
    );
    assert!(pattern.covers(&matched.address));
    for other in [
        "/",
        "/projects/",
        "/projects/a/",
        "/projects/a/edit/b/",
        "/other/a/edit/",
    ] {
        assert_eq!(pattern.matches(&asked(other).unwrap()), None, "{other}");
    }
}

#[test]
fn a_kind_has_its_own_route_or_the_fallback() {
    let routes = routes(&[
        "GET post",
        "GET fallback",
        "GET archive:tags",
        "GET /projects/{name}/",
    ])
    .unwrap();
    assert_eq!(routes.all().len(), 4);
    assert_eq!(routes.choose(&PageKind::Post).unwrap().0, 0);
    let tags = PageKind::Archive(TaxonomySlug::tags());
    assert_eq!(routes.choose(&tags).unwrap().0, 2);
    for kind in [
        PageKind::Page,
        PageKind::NotFound,
        PageKind::Archive(TaxonomySlug::categories()),
    ] {
        let fallback = Some((1, &RouteTarget::Fallback));
        assert_eq!(routes.choose(&kind), fallback, "{kind}");
    }
    let (number, target, matched) = routes.address(&asked("/projects/boat/").unwrap()).unwrap();
    assert_eq!(
        (number, target.to_string()),
        (3, "/projects/{name}/".to_owned())
    );
    assert_eq!(matched.segments.len(), 1);
    assert_eq!(routes.address(&asked("/projects/").unwrap()), None);
}

/// specs/031-feeds research R9.
#[test]
fn a_feed_has_a_route_of_its_own_or_none() {
    let [rss, atom] = [FeedFormat::Rss, FeedFormat::Atom].map(PageKind::Feed);
    let number = |texts: &[&str], kind| {
        let routes = routes(texts).unwrap();
        routes.choose(kind).map(|(number, _)| number)
    };
    // Neither the fallback nor a feed at an address of the theme's own answers the site's feeds.
    let others = ["GET fallback", "GET feed:rss /podcast/", "GET home"];
    assert_eq!(
        (number(&others, &rss), number(&others, &atom)),
        (None, None)
    );
    for both in [
        ["GET fallback", "GET feed", "GET feed:rss"],
        ["GET fallback", "GET feed:rss", "GET feed"],
    ] {
        let at = |text| both.iter().position(|one| *one == text);
        assert_eq!(number(&both, &rss), at("GET feed:rss"));
        assert_eq!(number(&both, &atom), at("GET feed"));
        // Routes for feeds answer nothing else.
        assert_eq!(number(&both, &PageKind::Home), Some(0));
    }
    let one = ["GET feed:atom", "GET fallback"];
    assert_eq!((number(&one, &rss), number(&one, &atom)), (None, Some(0)));

    let routes = routes(&others).unwrap();
    let (number, target, _) = routes.address(&asked("/Podcast").unwrap()).unwrap();
    assert_eq!(
        (number, target.to_string()),
        (1, "feed:rss /podcast/".to_owned())
    );
    assert!(target.is_feed() && !RouteTarget::Fallback.is_feed());
}

/// One address has one answer, whatever it is.
#[test]
fn feeds_at_the_same_addresses_conflict() {
    let first = || route("GET feed:rss /news/{name}/");
    for (other, problem) in [
        (
            "GET feed:rss /news/{name}/",
            RouteProblem::Twice { first: first() },
        ),
        (
            "GET feed:atom /news/{name}/",
            RouteProblem::Overlap { first: first() },
        ),
        (
            "GET feed:rss /{x}/boats/",
            RouteProblem::Overlap { first: first() },
        ),
        ("GET /news/boats/", RouteProblem::Overlap { first: first() }),
    ] {
        let problems = routes(&["GET fallback", "GET feed:rss /news/{name}/", other]);
        let expected = RoutesProblem {
            at: Some(2),
            problem,
        };
        assert_eq!(problems, Err(vec![expected]), "{other}");
    }
    let twice = routes(&["GET fallback", "GET feed", "GET feed"]).unwrap_err();
    assert_eq!(
        twice[0].problem,
        RouteProblem::Twice {
            first: route("GET feed")
        }
    );
}

#[test]
fn routes_that_conflict_are_refused_all_at_once() {
    let problems = routes(&[
        "GET post",
        "GET /a/{x}/",
        "GET post",
        "GET /{y}/b/",
        "GET /a/{x}/",
        "GET /a/{x}/c/",
    ])
    .unwrap_err();
    let first = || route("GET /a/{x}/");
    assert_eq!(
        problems,
        [
            (
                Some(2),
                RouteProblem::Twice {
                    first: route("GET post")
                }
            ),
            (Some(3), RouteProblem::Overlap { first: first() }),
            (Some(4), RouteProblem::Twice { first: first() }),
            (None, RouteProblem::NoFallback),
        ]
        .map(|(at, problem)| RoutesProblem { at, problem })
    );
    let twice = routes(&["GET fallback", "GET fallback"]).unwrap_err();
    assert_eq!(twice.len(), 1);
    assert_eq!(twice[0].at, Some(1));
}

#[test]
fn a_theme_has_at_most_two_hundred_routes() {
    let many = |count: usize| {
        let own = (1..count).map(|n| route(&format!("GET /a{n}/")));
        Routes::new(own.chain([route("GET fallback")]).collect())
    };
    assert!(many(Routes::MAX).is_ok());
    let problems = many(Routes::MAX + 1).unwrap_err();
    assert_eq!(
        problems,
        [RoutesProblem {
            at: None,
            problem: RouteProblem::TooMany
        }]
    );
}

#[test]
fn every_problem_says_what_to_do() {
    let first = route("GET post");
    for (problem, part) in [
        (RouteProblem::Method, "GET"),
        (RouteProblem::Kind, "archive:<taxonomy>"),
        (RouteProblem::Kind, "`feed:atom`"),
        (RouteProblem::Reserved, "/assets/"),
        (
            RouteProblem::Twice {
                first: first.clone(),
            },
            "GET post",
        ),
        (RouteProblem::Overlap { first }, "GET post"),
        (RouteProblem::TooMany, "200"),
        (RouteProblem::NoFallback, "GET fallback"),
        (RouteProblem::Syntax { reason: "so" }, "so"),
    ] {
        assert!(problem.to_string().contains(part), "{problem}");
    }
}

/// Patterns over two literals and names, so that many of them overlap.
fn patterns() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "B", "{}"]), 1..4).prop_map(|parts| {
        let parts = parts.iter().enumerate().map(|(at, part)| match *part {
            "{}" => format!("{{n{at}}}/"),
            literal => format!("{literal}/"),
        });
        std::iter::once("/".to_owned()).chain(parts).collect()
    })
}

/// Every address of 1 to 3 segments, each of which is one of the literals or something else.
fn addresses() -> Vec<Address> {
    let words = ["A", "b", "other"];
    let one = words.map(|word| vec![word]).to_vec();
    let longer = |shorter: &[Vec<&'static str>]| -> Vec<Vec<&'static str>> {
        shorter
            .iter()
            .flat_map(|rest| words.map(|word| [rest.as_slice(), &[word]].concat()))
            .collect()
    };
    let two = longer(&one);
    let three = longer(&two);
    [one, two, three]
        .concat()
        .into_iter()
        .filter_map(|segments| Address::new(segments).ok())
        .collect()
}

proptest! {
    #[test]
    fn a_pattern_is_written_as_it_is_read(text in patterns()) {
        let pattern = RoutePattern::parse(&text).unwrap();
        prop_assert_eq!(pattern.to_string(), text);
    }

    #[test]
    fn two_overlap_exactly_when_an_address_is_that_of_both(one in patterns(), another in patterns()) {
        let one = RoutePattern::parse(&one).unwrap();
        let another = RoutePattern::parse(&another).unwrap();
        let both = addresses().iter().any(|at| one.covers(at) && another.covers(at));
        prop_assert_eq!(one.overlaps(&another), both);
        prop_assert_eq!(another.overlaps(&one), both);
    }

    #[test]
    fn no_text_makes_reading_a_route_panic(text in "\\PC{0,40}") {
        let _ = Route::parse(&text);
        let _ = Route::parse(&format!("GET {text}"));
        let _ = Route::parse(&format!("GET /{text}/"));
    }
}
