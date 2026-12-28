//! Contract tests of the widgets of a page: what templates get, and which links are marked
//! (specs/035-theme-regions-widgets contracts/host-interface.md, FR-012, FR-021).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;
use std::sync::atomic::Ordering;

use application::extensions::Invocation;
use application::menus::Here;
use application::regions::{for_page, prepare};
use application::serving::{Answer, AnswerError};
use application::visibility::Visitors;
use domain::address::Address;
use domain::template::Value;
use testkit::fakes::FakeSandbox;
use testkit::packages::Package;

use crate::history::published;
use crate::menu_prepare::BOATS;
use crate::nth::Nth;
use crate::region_prepare::{placing, sidebar, text, widgets_of, with_sidebar};
use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{PLAIN, activated, called, now, post, rendered, says, site, theme_module};

/// Two regions in a manifest.
pub const REGIONS: &str = "[templates.regions.sidebar]\ndescription = \"Beside\"\n\
                       [templates.regions.footer]\ndescription = \"Below\"\n";

pub const PAGE: &str = r#"{"template":"post"}"#;

/// `served` through a theme whose manifest ends with `more`, whose handler gives `answers`.
pub fn through(mut served: Served, more: &str, answers: &[Invocation]) -> Served {
    let package = Package::theme(PLAIN, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.12\"")
        .routing(
            &["GET fallback", "GET /own/", "GET feed:rss"],
            &theme_module(),
        )
        .with("templates/news.xml", b"rss")
        .stating(more);
    let base = served.site.base_address();
    themes(&mut served).active = Some(activated(package, &served.themes.engine, base));
    let answers = answers.iter().cloned();
    themes(&mut served).sandbox = FakeSandbox::default().running(&theme_module(), answers);
    served
}

/// A site with twelve posts of the category `boats`, and a page.
pub fn content() -> Served {
    let posts: Vec<_> = (1..=12)
        .map(|day| {
            let fields = "categories = [\"boats\"]\ntags = [\"t\"]";
            let text = post(&format!("P{day}"), day, fields, "Hi\n");
            (format!("content/posts/p{day}.md"), text)
        })
        .collect();
    let about = published("", "Us\n");
    let mut files = vec![
        ("content/taxonomies/categories.toml", BOATS),
        ("content/pages/about.md", about.as_str()),
    ];
    let posts = posts.iter();
    files.extend(posts.map(|(path, text)| (path.as_str(), text.as_str())));
    site(&files)
}

/// The value `regions` that the template for `request` got.
fn given(served: &Served, request: &str) -> Option<Value> {
    let answer = ask(served, request, now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{request}: {answer:?}");
    rendered(served).1.part("regions").cloned()
}

#[test]
fn a_template_gets_every_declared_region_with_its_widgets() {
    let widgets = [
        "widget = \"recent-posts\", count = 1, dates = true",
        "widget = \"tag-cloud\", title = \"\"",
        "widget = \"recent-posts\", term = \"categories:empty\"",
    ];
    let served = through(with_sidebar(content(), &widgets), REGIONS, &[says(PAGE)]);
    let regions = given(&served, "/about/").unwrap();
    let names: Vec<_> = regions.members().map(|(name, _)| name).collect();
    assert_eq!(names, ["footer", "sidebar"]);
    assert_eq!(widgets_of(&regions, "footer"), []);
    let link = |name, shown: &str, address: &str| {
        [
            (name, Value::text(shown)),
            ("address", Value::text(address)),
            ("current", Value::Bool(false)),
        ]
    };
    let instant = "2026-01-12T00:00:00Z";
    let newest = link("title", "P12", "/2026/01/12/p12/");
    let newest = Value::fields(newest.into_iter().chain([("date", Value::text(instant))]));
    let tag = [("count", Value::Integer(12)), ("size", Value::Integer(1))];
    let tag = Value::fields(link("name", "t", "/tag/t/").into_iter().chain(tag));
    let [posts, tags] = widgets_of(&regions, "sidebar").try_into().unwrap();
    let html = |widget: &Value| {
        let html = widget.part("html").cloned().unwrap();
        assert!(matches!(html, Value::Html(_)), "{html:?}");
        html
    };
    let expected = Value::fields([
        ("kind", Value::text("recent-posts")),
        ("title", Value::text("Recent posts")),
        ("html", html(&posts)),
        ("items", Value::list([newest])),
    ]);
    assert_eq!(posts, expected);
    let expected = Value::fields([
        ("kind", Value::text("tag-cloud")),
        ("html", html(&tags)),
        ("terms", Value::list([tag])),
    ]);
    assert_eq!(tags, expected);
}

#[test]
fn a_region_that_the_theme_lacks_is_not_told() {
    let toml = "[regions]\nside = [{ widget = \"search\" }]\n";
    let served = through(placing(content(), toml), REGIONS, &[says(PAGE)]);
    let regions = given(&served, "/").unwrap();
    let names: Vec<_> = regions.members().map(|(name, _)| name).collect();
    assert_eq!(names, ["footer", "sidebar"]);
    assert_eq!(widgets_of(&regions, "sidebar"), []);
}

/// The addresses that are marked in the sidebar for `request`, as the values and the plain forms say.
fn marked(served: &Served, request: &str) -> Vec<String> {
    let mut found = Vec::new();
    for widget in widgets_of(&given(served, request).unwrap(), "sidebar") {
        let lists = ["items", "terms", "periods", "entries"];
        let list = lists.iter().find_map(|name| widget.part(name)).unwrap();
        let entries = list.entries();
        let current = entries.filter(|entry| text(entry, "current") == "true");
        let current: Vec<_> = current.map(|entry| text(entry, "address")).collect();
        let html = text(&widget, "html");
        assert_eq!(
            html.matches("aria-current").count(),
            current.len(),
            "{html}"
        );
        for address in &current {
            let link = format!("<a href=\"{address}\" aria-current=\"page\">");
            assert!(html.contains(&link), "{html}");
        }
        found.extend(current);
    }
    found
}

#[test]
fn the_links_to_the_page_are_marked_in_every_widget() {
    let toml = "[menus]\nm = [{ term = \"categories:boats\" }, { address = \"/?a=1\", label = \"A\" }]\n\
                [regions]\nsidebar = [{ widget = \"recent-posts\", count = 2 }, { widget = \"categories\" }, \
                { widget = \"tag-cloud\" }, { widget = \"archives\" }, { widget = \"menu\", menu = \"m\" }]\n";
    let served = through(placing(content(), toml), REGIONS, &[says(PAGE)]);
    let boats = "/category/boats/";
    for (request, expected) in [
        ("/2026/01/12/p12/", vec!["/2026/01/12/p12/"]),
        // It is not among the two, and its archives are not marked for it.
        ("/2026/01/03/p3/", vec![]),
        (boats, vec![boats, boats]),
        ("/category/boats/page/2/", vec![boats, boats]),
        ("/tag/t/", vec!["/tag/t/"]),
        ("/2026/01/", vec!["/2026/01/"]),
        ("/2026/01/page/2/", vec!["/2026/01/"]),
        ("/2026/", vec![]),
        ("/", vec![]),
        ("/?a=1", vec!["/?a=1"]),
        ("/about/", vec![]),
        ("/nothing/", vec![]),
    ] {
        assert_eq!(marked(&served, request), expected, "{request}");
    }
}

#[test]
fn what_is_the_same_on_every_page_is_shared() {
    let widgets = ["widget = \"recent-posts\"", "widget = \"tag-cloud\""];
    let served = with_sidebar(content(), &widgets);
    let visitors = Visitors::new(&served.index, now());
    let (regions, _) = prepare(&visitors, &served.site, &served.markup).unwrap();
    let page = |segments: Option<&[&str]>| {
        let key = segments.map(|segments| Address::new(segments).unwrap().key());
        let here = key.as_ref().map(|page| Here { page, query: None });
        widgets_of(
            &for_page(&regions, [&sidebar()], &[], here).value(),
            "sidebar",
        )
    };
    let same = |one: &Value, other: &Value| match (one, other) {
        (Value::Fields(one), Value::Fields(other)) => Arc::ptr_eq(one, other),
        _ => false,
    };
    let whole = page(None);
    let shared = |page: Vec<Value>| -> Vec<bool> {
        let both = page.iter().zip(&whole);
        both.map(|(one, other)| same(one, other)).collect()
    };
    assert_eq!(shared(page(Some(&["elsewhere"]))), [true, true]);
    assert_eq!(shared(page(Some(&["tag", "t"]))), [true, false]);
}

#[test]
fn while_the_widgets_hold_nothing_is_read_for_them() {
    let of = |widgets: &[&str]| {
        let served = with_sidebar(content(), widgets);
        through(served, REGIONS, &[says(PAGE)])
    };
    let reads = |served: &Served| {
        served.index.left.store(1_000, Ordering::Relaxed);
        given(served, "/tag/t/").unwrap();
        1_000 - served.index.left.load(Ordering::Relaxed)
    };
    let some = of(&["widget = \"recent-posts\"", "widget = \"tag-cloud\""]);
    let none = of(&[]);
    let (first, second) = (reads(&some), reads(&some));
    let (without, again) = (reads(&none), reads(&none));
    assert!(first > without, "{first} {without}");
    assert_eq!(second, again);
}

#[test]
fn an_index_that_cannot_be_read_gives_no_page() {
    let main = "[menus]\nm = [{ item = \"pages/about\" }]\n[menu_locations]\nprimary = \"m\"\n\
                [regions]\nsidebar = [{ widget = \"recent-posts\" }]\n";
    let failing = |served: &Served, path: &str| {
        let failed = (0..).take_while(|left| {
            served.index.left.store(*left, Ordering::Relaxed);
            ask(served, path, now()) == Err(AnswerError::Index(Nth::<()>::failure()))
        });
        failed.count()
    };
    // A built-in page has the menu, which is prepared with the widgets.
    let built_in = placing(content(), main);
    let fewer = failing(&content(), "/about/");
    assert!(failing(&built_in, "/about/") > fewer);
    // An address of the theme's own needs nothing but its menus and widgets.
    let served = through(built_in, REGIONS, &[says(PAGE)]);
    let failed = failing(&served, "/own/");
    assert!(failed > 2, "{failed}");
}

#[test]
fn a_theme_without_regions_a_feed_and_code_are_told_nothing() {
    let served = || with_sidebar(content(), &["widget = \"recent-posts\""]);
    let plain = through(served(), "", &[says(PAGE)]);
    assert_eq!(given(&plain, "/about/"), None);
    let feed = says(r#"{"template":"news.xml"}"#);
    let news = through(served(), REGIONS, &[feed]);
    let _ = ask(&news, "/feed/", now()).unwrap();
    let made = news.themes.engine.rendered();
    assert_ne!(made.len(), 0);
    let mut made = made.iter();
    assert!(made.all(|(_, context)| context.part("regions").is_none()));
    let code = through(served(), REGIONS, &[says(PAGE)]);
    given(&code, "/about/").unwrap();
    let (_, request, _) = called(&code);
    assert!(!request.contains("regions"), "{request}");
}

#[test]
fn a_value_of_that_name_from_the_theme_goes_first() {
    let served = with_sidebar(content(), &["widget = \"search\""]);
    let own = says(r#"{"template":"post","context":{"regions":"mine"}}"#);
    let served = through(served, REGIONS, &[own]);
    assert_eq!(given(&served, "/about/"), Some(Value::text("mine")));
}
