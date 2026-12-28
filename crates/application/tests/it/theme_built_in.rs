//! The built-in pages: what is shown when a theme shows nothing (specs/025-theme-runtime FR-031 to
//! FR-033, research R19).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure fails the test"
)]

use std::time::Duration;

use application::extensions::Invocation;
use application::serving::Answer;
use application::themes::BuiltInPages;
use domain::extension::Ending;
use domain::template::{RenderReason, TemplateName, Value};
use testkit::fakes::{FakeSandbox, FakeTemplates};

use crate::history::published;
use crate::menu_prepare::{lines, menus, primary, with_menus};
use crate::region_prepare::with_sidebar;
use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{now, post, rendered, says, site, theme_module, themed};

/// A request for each kind of page, the template that shows it, and its status.
const KINDS: [(&str, &str, u16); 10] = [
    ("/", "listing", 200),
    ("/2026/01/02/a/", "item", 200),
    ("/about/", "item", 200),
    ("/recipes/soup/", "item", 200),
    ("/recipes/", "listing", 200),
    ("/tag/new/", "listing", 200),
    ("/author/ana/", "listing", 200),
    ("/2026/", "listing", 200),
    ("/search/", "search", 200),
    ("/nothing/", "not-found", 404),
];

fn content() -> Served {
    site(&[
        (
            "content/posts/a.md",
            &post("A", 2, "tags = [\"new\"]", "Hi\n"),
        ),
        ("content/pages/about.md", &published("", "Us\n")),
        ("content/recipes/soup.md", &post("Soup", 3, "", "Hot\n")),
    ])
}

/// Checks that `served` shows the built-in page for each kind.
fn shows_built_in(served: &Served, case: &str) {
    for (request, template, status) in KINDS {
        let answer = ask(served, request, now()).unwrap();
        let Answer::BuiltIn(page) = answer else {
            panic!("{case}: {request}: {answer:?}");
        };
        let html = format!("built-in {}", template.replace('-', " "));
        let of = (page.status, page.html.as_str(), page.route.as_deref());
        assert_eq!(of, (status, html.as_str(), None), "{case}: {request}");
        assert_eq!((page.headers, page.added), (vec![], vec![]));
        assert_eq!(rendered(served).0.as_str(), template);
    }
}

#[test]
fn without_a_theme_every_kind_of_page_is_built_in() {
    let served = content();
    shows_built_in(&served, "no theme");
    assert_eq!(served.themes.sandbox.calls(), []);
}

#[test]
fn a_theme_that_gives_no_page_is_replaced_by_the_built_in_pages() {
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    for ending in [fault, Ending::OutOfWork, Ending::OutOfTime, Ending::Busy] {
        let result = Invocation::ended(ending.clone());
        let sandbox = FakeSandbox::default().running(&theme_module(), [result]);
        let served = themed(content(), &["GET fallback"], sandbox);
        // Beyond the fifth failure, it is in quarantine.
        shows_built_in(&served, ending.as_str());
        let calls = served.themes.sandbox.calls().len();
        assert_eq!(
            calls,
            if ending == Ending::Busy {
                KINDS.len()
            } else {
                5
            }
        );
    }
}

#[test]
fn a_built_in_page_gets_the_site_and_what_was_found_and_nothing_of_the_theme() {
    let sandbox = FakeSandbox::default().running(
        &theme_module(),
        [says(r#"{"template":"none","context":{"mine":1}}"#)],
    );
    let served = themed(content(), &["GET fallback"], sandbox);
    ask(&served, "/2026/01/02/a/", now()).unwrap();
    let Value::Fields(context) = rendered(&served).1 else {
        panic!("a context has names");
    };
    let names: Vec<&str> = context.keys().map(AsRef::as_ref).collect();
    assert_eq!(names, ["discovery", "found", "site"]);
}

/// The menu that the built-in page for `request` got: each entry on a line, as [`lines`] writes it.
fn menu(served: &Served, request: &str) -> Option<Vec<String>> {
    ask(served, request, now()).unwrap();
    rendered(served).1.part("menu").map(lines)
}

/// specs/034-navigation-menus FR-025.
#[test]
fn a_built_in_page_gets_the_menu_of_the_header() {
    let entries = "{item = \"pages/about\", below = [{listing = \"posts\"}, {item = \"posts/later\", label = \"L\"}]}";
    let served = with_menus(content(), primary(entries));
    // The front page, its next page, a page, and what is not there.
    let about = menu(&served, "/about/").unwrap();
    assert_eq!(about.len(), 2, "{about:?}");
    assert_ne!(menu(&served, "/").unwrap(), about);
    assert_eq!(menu(&served, "/recipes/"), menu(&served, "/nothing/"));
    assert_eq!(menu(&served, "/feed/"), None);
    // A theme that has no place for it fails: the page is as without one.
    let without = menu(&served, "/recipes/");
    let bad = Invocation::ended(Ending::OutOfWork);
    let sandbox = FakeSandbox::default().running(&theme_module(), [bad]);
    let failing = themed(served, &["GET fallback"], sandbox);
    assert_eq!(menu(&failing, "/recipes/"), without);
    assert_eq!(menu(&failing, "/about/"), Some(about));
    // Nothing of it can be seen, and a menu for another place.
    let hidden = with_menus(
        content(),
        primary("{item = \"posts/later\", label = \"L\"}"),
    );
    assert_eq!(menu(&hidden, "/about/"), Some(vec![]));
    let other = "[menus]\nmain = [{address = \"/x\", label = \"X\"}]\n[menu_locations]\nfooter = \"main\"\n";
    assert_eq!(menu(&with_menus(content(), menus(other)), "/about/"), None);
}

/// specs/035-theme-regions-widgets FR-028: whether there is no theme, or one with a region that fails.
#[test]
fn a_built_in_page_gets_no_widgets() {
    let placed = || with_sidebar(content(), &["widget = \"recent-posts\""]);
    let bad = Invocation::ended(Ending::OutOfWork);
    let sandbox = FakeSandbox::default().running(&theme_module(), [bad]);
    let sites = [placed(), themed(placed(), &["GET fallback"], sandbox)];
    for served in sites {
        for request in ["/", "/about/", "/nothing/", "/feed/"] {
            let without = content();
            ask(&without, request, now()).unwrap();
            ask(&served, request, now()).unwrap();
            assert_eq!(rendered(&served), rendered(&without), "{request}");
        }
    }
}

#[test]
fn a_built_in_page_that_cannot_be_made_is_a_failure() {
    let mut served = content();
    let name = TemplateName::new("item").unwrap();
    let engine = FakeTemplates::default().failing(&name, RenderReason::TooMuchWork);
    let sources = [
        ("item", ""),
        ("listing", ""),
        ("search", ""),
        ("not-found", ""),
        ("feed.rss.xml", ""),
        ("feed.atom.xml", ""),
    ];
    themes(&mut served).built_in = BuiltInPages::compile(&engine, &sources);
    let answer = ask(&served, "/about/", now()).unwrap();
    assert!(
        matches!(&answer, Answer::ThemeFailed { reason } if reason.contains("item:1:1")),
        "{answer:?}"
    );
    themes(&mut served).built_in = None;
    let answer = ask(&served, "/", now()).unwrap();
    assert!(matches!(answer, Answer::ThemeFailed { .. }), "{answer:?}");
}

#[test]
fn built_in_pages_need_their_four_templates() {
    let engine = FakeTemplates::default();
    let all = [
        ("item", ""),
        ("listing", ""),
        ("search", ""),
        ("not-found", ""),
        ("feed.rss.xml", ""),
        ("feed.atom.xml", ""),
        ("layout", ""),
    ];
    assert!(BuiltInPages::compile(&engine, &all).is_some());
    for missing in 0..4 {
        let mut some = all.to_vec();
        some.remove(missing);
        assert!(BuiltInPages::compile(&engine, &some).is_none());
    }
    let broken = engine.finding(
        &TemplateName::new("layout").unwrap(),
        application::configuration::ProblemCode::TemplateSyntax,
        1,
        1,
    );
    assert!(BuiltInPages::compile(&broken, &all).is_none());
}

#[test]
fn an_answer_is_ready_for_the_moment_a_quarantine_ends() {
    let bad = Invocation::ended(Ending::OutOfWork);
    let results = [&bad, &bad, &bad, &bad, &bad].map(Clone::clone).to_vec();
    let results = results.into_iter().chain([says(r#"{"template":"post"}"#)]);
    let sandbox = FakeSandbox::default().running(&theme_module(), results);
    let mut served = themed(content(), &["GET fallback"], sandbox);
    for _ in 0..7 {
        let answer = ask(&served, "/", now()).unwrap();
        assert!(matches!(answer, Answer::BuiltIn(_)), "{answer:?}");
    }
    // A minute later, a trial that succeeds ends it.
    themes(&mut served).began = served
        .themes
        .began
        .checked_sub(Duration::from_secs(61))
        .unwrap();
    let answer = ask(&served, "/", now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{answer:?}");
}
