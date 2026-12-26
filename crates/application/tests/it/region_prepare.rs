//! Contract tests of preparing widgets: what visitors see of each, and how long
//! (specs/035-theme-regions-widgets research R5, R6, contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use application::configuration::{SourceFile, validate_site};
use application::regions::{PreparedRegions, for_page, prepare};
use application::serving::Validity;
use application::visibility::Visitors;
use domain::menu::LocationName;
use domain::template::Value;
use jiff::Timestamp;
use testkit::packages::document;
use testkit::telemetry::capture;

use crate::history::{SITE, published};
use crate::nth::Nth;
use crate::served::Served;
use crate::support;
use crate::themed::{SETTINGS, post, site_with};

/// The region of these tests.
pub fn sidebar() -> LocationName {
    LocationName::new("sidebar").unwrap()
}

/// `served` with `toml` after the settings that the sites of these tests have.
pub fn placing(mut served: Served, toml: &str) -> Served {
    let file = SourceFile {
        path: PathBuf::from(support::site()),
        root: document(&format!("{SITE}{SETTINGS}{toml}")),
    };
    let site = validate_site(&file).unwrap();
    served.site = served
        .site
        .with_menus(site.menus().clone())
        .with_regions(site.regions().clone());
    served
}

/// `served` with the sidebar `widgets`, each the settings of one in a line.
pub fn with_sidebar(served: Served, widgets: &[&str]) -> Served {
    let widgets: Vec<_> = widgets.iter().map(|one| format!("{{ {one} }}")).collect();
    placing(
        served,
        &format!("[regions]\nsidebar = [{}]\n", widgets.join(", ")),
    )
}

/// The widgets in the region `region` of the value `regions`.
pub fn widgets_of(regions: &Value, region: &str) -> Vec<Value> {
    let widgets = regions.part(region).and_then(|one| one.part("widgets"));
    widgets.unwrap().entries().cloned().collect()
}

/// The text of the part `name` of `value`; `-` for none.
pub fn text(value: &Value, name: &str) -> String {
    let part = value.part(name);
    let number = part.and_then(|part| match part {
        Value::Integer(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        other => other.written().map(str::to_owned),
    });
    number.unwrap_or_else(|| "-".to_owned())
}

/// The entries of the list `name` of `widget`, each as its parts `parts`, with those `below` after a `>`.
fn told(widget: &Value, name: &str, parts: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    add(widget.part(name).unwrap(), parts, "", &mut lines);
    lines
}

fn add(list: &Value, parts: &[&str], before: &str, lines: &mut Vec<String>) {
    for entry in list.entries() {
        let parts_of: Vec<_> = parts.iter().map(|part| text(entry, part)).collect();
        lines.push(format!("{before}{}", parts_of.join(" ")));
        if let Some(below) = entry.part("below") {
            add(below, parts, &format!("{before}>"), lines);
        }
    }
}

fn moment(text: &str) -> Timestamp {
    text.parse().unwrap()
}

const FIRST: &str = "2026-06-01T00:00:00Z";
const SOON: &str = "2026-06-10T00:00:00Z";
const LATE: &str = "2026-06-20T00:00:00Z";

fn prepared(served: &Served, at: &str) -> (PreparedRegions, Validity) {
    let visitors = Visitors::new(&served.index, moment(at));
    prepare(&visitors, &served.site, &served.markup).unwrap()
}

/// The widgets that visitors see in the sidebar at `at`.
fn seen(served: &Served, at: &str) -> Vec<Value> {
    let regions = for_page(&prepared(served, at).0, [&sidebar()], &[], None);
    widgets_of(&regions.value(), "sidebar")
}

/// The one widget that `settings` place on `served`.
fn only(served: Served, settings: &str, at: &str) -> Value {
    let served = with_sidebar(served, &[settings]);
    let mut widgets = seen(&served, at);
    assert_eq!(widgets.len(), 1, "{settings}");
    widgets.remove(0)
}

/// Whether visitors see nothing of the widget with `settings` on `served`.
fn nothing(served: Served, settings: &str) -> bool {
    seen(&with_sidebar(served, &[settings]), FIRST).is_empty()
}

const CATEGORIES: &str = "[[terms]]\npath = \"boats\"\nname = \"Boats\"\n\
                          [[terms]]\npath = \"boats-old\"\nname = \"Old boats\"\n\
                          [[terms]]\npath = \"boats/sail\"\nname = \"Sail & <b>\"\n\
                          [[terms]]\npath = \"boats/motor\"\nname = \"Motor\"\n\
                          [[terms]]\npath = \"empty\"\nname = \"Empty\"\n";

/// A post at `date` with `fields`.
fn at(title: &str, date: &str, fields: &str) -> String {
    published(&format!("date = {date}\n{fields}"), "Text\n")
        .replace("title = \"T\"", &format!("title = \"{title}\""))
}

/// A site whose settings begin with `first`, with something hidden of every kind.
fn site_of(first: &str) -> Served {
    let draft = |text: String| text.replace("published", "draft");
    let old = "2019-03-05T00:00:00Z";
    let sail = "categories = [\"boats/sail\"]\ntags = [\"b\", \"a\"]\ntopics = [\"x\"]";
    let motor = "categories = [\"boats/motor\"]\ntags = [\"b\"]\nsticky = true";
    let both = "categories = [\"boats/motor\", \"boats/sail\"]\ntags = [\"b2\", \"b\"]";
    let page = published("topics = [\"x\"]", "Us\n");
    site_with(
        first,
        "",
        &[
            ("content/taxonomies/categories.toml", CATEGORIES),
            (
                "content/taxonomies/tags.toml",
                "[[terms]]\npath = \"b2\"\nname = \"B2\"\n",
            ),
            (
                "content/taxonomies/topics.toml",
                "[[terms]]\npath = \"x\"\nname = \"x\"\n",
            ),
            ("content/posts/one.md", &post("One", 1, sail, "Hi\n")),
            ("content/posts/two.md", &post("Two", 2, motor, "Hi\n")),
            ("content/posts/three.md", &post("Three", 3, both, "Hi\n")),
            (
                "content/posts/old.md",
                &at("Old", old, "categories = [\"boats-old\"]"),
            ),
            (
                "content/posts/next.md",
                &at("Next", SOON, "categories = [\"boats\"]\ntags = [\"next\"]"),
            ),
            (
                "content/posts/draft.md",
                &draft(post("No", 4, "tags = [\"secret\"]", "No\n")),
            ),
            ("content/pages/about.md", &page),
            ("content/recipes/soup.md", &post("Soup", 3, "", "Hot\n")),
        ],
    )
}

fn site() -> Served {
    site_of(SITE)
}

#[test]
fn recent_posts_are_the_newest_whether_sticky_or_not() {
    let titles = |settings: &str, at: &str| {
        let widget = only(site(), &format!("widget = \"recent-posts\"{settings}"), at);
        told(&widget, "items", &["title"])
    };
    assert_eq!(titles("", FIRST), ["Three", "Two", "One", "Old"]);
    assert_eq!(titles("", SOON), ["Next", "Three", "Two", "One", "Old"]);
    assert_eq!(titles(", count = 2", FIRST), ["Three", "Two"]);
    assert_eq!(titles(", type = \"recipes\"", FIRST), ["Soup"]);
    let sail = ", term = \"categories:boats/sail\"";
    assert_eq!(titles(sail, FIRST), ["Three", "One"]);
    let boats = ", term = \"categories:boats\", count = 1";
    assert_eq!(titles(boats, FIRST), ["Three"]);
}

#[test]
fn recent_posts_have_their_dates_only_if_the_owner_wants_them() {
    let first = SITE.replace("\"UTC\"", "\"America/New_York\"");
    let settings = "widget = \"recent-posts\", count = 1";
    let plain = only(site_of(&first), settings, FIRST);
    let parts = ["title", "address", "current", "date"];
    let three = "Three /2026/01/02/three/ false";
    assert_eq!(told(&plain, "items", &parts), [format!("{three} -")]);
    assert!(!text(&plain, "html").contains("<time"));
    let dated = only(site_of(&first), &format!("{settings}, dates = true"), FIRST);
    let instant = "2026-01-03T00:00:00Z";
    assert_eq!(
        told(&dated, "items", &parts),
        [format!("{three} {instant}")]
    );
    // The day is that of the site.
    let time = format!("<time datetime=\"{instant}\">2026-01-02</time>");
    assert!(text(&dated, "html").contains(&time), "{dated:?}");
}

#[test]
fn categories_are_a_tree_or_one_list_with_the_counts_of_their_archives() {
    let parts = ["name", "address", "count"];
    let of = |settings: &str| {
        let widget = only(site(), &format!("widget = \"categories\"{settings}"), FIRST);
        told(&widget, "terms", &parts)
    };
    let tree = [
        "Boats /category/boats/ -",
        ">Motor /category/boats/motor/ -",
        ">Sail & <b> /category/boats/sail/ -",
        "Old boats /category/boats-old/ -",
    ];
    assert_eq!(of(""), tree);
    let flat = [
        "Boats /category/boats/ 3",
        "Motor /category/boats/motor/ 2",
        "Sail & <b> /category/boats/sail/ 2",
        "Old boats /category/boats-old/ 1",
    ];
    assert_eq!(of(", counts = true, nested = false"), flat);
    // A taxonomy of posts and pages counts both, as its archive has both.
    let topics = of(", taxonomy = \"topics\", counts = true");
    assert_eq!(topics, ["x /topics/x/ 2"]);
}

#[test]
fn tags_are_the_most_used_by_their_names() {
    let of = |settings: &str, at: &str| {
        let widget = only(site(), &format!("widget = \"tag-cloud\"{settings}"), at);
        told(&widget, "terms", &["name", "address", "count", "size"])
    };
    let all = ["a /tag/a/ 1 1", "b /tag/b/ 3 5", "B2 /tag/b2/ 1 1"];
    assert_eq!(of("", FIRST), all);
    // Among equals the first by name are chosen.
    assert_eq!(of(", count = 2", FIRST), all[..2]);
    assert_eq!(of(", count = 1", FIRST), ["b /tag/b/ 3 1"]);
    let later = of("", SOON);
    assert_eq!(later.last().unwrap(), "next /tag/next/ 1 1");
    let boats = of(", taxonomy = \"categories\", count = 1", FIRST);
    assert_eq!(boats, ["Boats /category/boats/ 3 1"]);
}

#[test]
fn archives_have_the_periods_with_posts_in_the_zone_of_the_site() {
    let parts = ["name", "year", "month", "address", "count"];
    let of = |served: Served, settings: &str| {
        let widget = only(served, &format!("widget = \"archives\"{settings}"), FIRST);
        told(&widget, "periods", &parts)
    };
    // Between them are years without any.
    let months = ["2026-01 2026 1 /2026/01/ -", "2019-03 2019 3 /2019/03/ -"];
    assert_eq!(of(site(), ""), months);
    assert_eq!(of(site(), ", count = 1"), months[..1]);
    let years = ["2026 2026 - /2026/ 3", "2019 2019 - /2019/ 1"];
    assert_eq!(of(site(), ", by = \"year\", counts = true"), years);
    // The first and the last instant of January in New York.
    let edges = |date: &str| {
        let first = SITE.replace("\"UTC\"", "\"America/New_York\"");
        let post = at("Edge", date, "");
        let served = site_with(&first, "", &[("content/posts/edge.md", &post)]);
        of(served, "")
    };
    let of_month = |month: u8| [format!("2026-{month:02} 2026 {month} /2026/{month:02}/ -")];
    assert_eq!(edges("2026-01-01T05:00:00Z"), of_month(1));
    assert_eq!(edges("2026-02-01T04:59:59Z"), of_month(1));
    assert_eq!(edges("2026-02-01T05:00:00Z"), of_month(2));
}

#[test]
fn a_search_a_menu_and_html_are_shown() {
    let blog = SITE.replace("example.com/", "example.com/blog/");
    let search = only(site_of(&blog), "widget = \"search\"", FIRST);
    assert_eq!(text(&search, "address"), "/blog/search/");
    assert!(text(&search, "html").contains("<form action=\"/blog/search/\">"));
    let menu = "[menus]\nm = [{ item = \"pages/about\", below = [{ item = \"posts/draft\" }] }]\n\
                [regions]\nsidebar = [{ widget = \"menu\", menu = \"m\" }]\n";
    let widgets = seen(&placing(site(), menu), FIRST);
    let parts = ["label", "address", "current", "above_current"];
    let entries = told(widgets.first().unwrap(), "entries", &parts);
    assert_eq!(entries, ["T /about/ false false"]);
    // What is unclosed is closed.
    let html = only(site(), "widget = \"html\", html = \"<p>Hi\"", FIRST);
    assert_eq!(text(&html, "html"), "<p>Hi</p>");
    assert_eq!(text(&html, "kind"), "html");
}

#[test]
fn what_has_nothing_to_show_is_left_out() {
    let none = SITE.to_owned() + "[search]\nenabled = false\n";
    assert!(nothing(site_of(&none), "widget = \"search\""));
    for settings in [
        "widget = \"recent-posts\", term = \"categories:empty\"",
        "widget = \"recent-posts\", term = \"categories:gone\"",
        "widget = \"html\", html = \"\"",
        "widget = \"html\", html = \" \"",
        "widget = \"html\", html = \"<script>a()</script>\"",
        "widget = \"html\", html = \"<h2 id='a'>A</h2>\"",
    ] {
        assert!(nothing(site(), settings), "{settings}");
    }
    let menu = "[menus]\nm = [{ item = \"posts/draft\" }]\n\
                [regions]\nsidebar = [{ widget = \"menu\", menu = \"m\" }]\n";
    assert_eq!(seen(&placing(site(), menu), FIRST), []);
    let empty = || site_with(SITE, "", &[]);
    for kind in ["recent-posts", "categories", "tag-cloud", "archives"] {
        assert!(nothing(empty(), &format!("widget = \"{kind}\"")), "{kind}");
    }
}

#[test]
fn titles_are_the_usual_ones_the_owners_or_none() {
    let title = |served: Served, settings: &str| {
        let widget = only(served, settings, FIRST);
        [text(&widget, "title"), text(&widget, "title_language")]
    };
    for (settings, usual, own) in [
        ("widget = \"recent-posts\"", "Recent posts", true),
        (
            "widget = \"recent-posts\", type = \"recipes\"",
            "Recipes",
            false,
        ),
        ("widget = \"categories\"", "Categories", true),
        (
            "widget = \"categories\", taxonomy = \"topics\"",
            "Topics",
            false,
        ),
        ("widget = \"tag-cloud\"", "Tags", true),
        (
            "widget = \"tag-cloud\", taxonomy = \"categories\"",
            "Categories",
            true,
        ),
        ("widget = \"search\"", "Search", true),
        ("widget = \"archives\"", "Archives", true),
        ("widget = \"html\", html = \"<p>a</p>\"", "-", false),
    ] {
        // On a site in another language, the host's own words are marked.
        for (language, marked) in [("", false), ("en-GB", false), ("de-AT", true)] {
            let line = format!("{SITE}[site]\nlanguage = \"{language}\"\n");
            let first = if language.is_empty() { SITE } else { &line };
            let is = if marked && own { "en" } else { "-" };
            assert_eq!(title(site_of(first), settings), [usual, is], "{settings}");
        }
        let line = format!("{SITE}[site]\nlanguage = \"de\"\n");
        let own = format!("{settings}, title = \"<b>Mine\"");
        assert_eq!(title(site_of(&line), &own), ["<b>Mine", "-"]);
        let none = format!("{settings}, title = \"\"");
        assert_eq!(title(site_of(&line), &none), ["-", "-"]);
    }
}

#[test]
fn a_list_of_categories_has_at_most_500_terms() {
    let paths = (0..300).flat_map(|at| [format!("t{at:03}"), format!("t{at:03}/x")]);
    let terms = paths.map(|path| format!("[[terms]]\npath = \"{path}\"\nname = \"T\"\n"));
    let terms = terms.collect::<Vec<_>>().concat();
    let posts = (0..3).map(|post| {
        let names: Vec<String> = (0..100)
            .map(|at| format!("\"t{:03}/x\"", post * 100 + at))
            .collect();
        let fields = format!("categories = [{}]", names.join(", "));
        (
            format!("content/posts/p{post}.md"),
            self::post("P", 1, &fields, "Hi\n"),
        )
    });
    let posts: Vec<_> = posts.collect();
    let posts = posts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()));
    let files = [("content/taxonomies/categories.toml", terms.as_str())];
    let files: Vec<_> = files.into_iter().chain(posts).collect();
    let served = site_with(SITE, "", &files);
    let widget = only(served, "widget = \"categories\"", FIRST);
    let terms = told(&widget, "terms", &["address"]);
    assert_eq!(terms.len(), 500);
    assert_eq!(terms.last().unwrap(), ">/category/t249/x/");
}

#[test]
fn widgets_hold_until_an_item_may_change_them() {
    let holds = |widgets: &[&str], at: &str| {
        let (_, validity) = prepared(&with_sidebar(site(), widgets), at);
        (validity.from, validity.until)
    };
    let (first, soon) = (Some(moment(FIRST)), Some(moment(SOON)));
    for list in ["recent-posts", "categories", "tag-cloud", "archives"] {
        let widget = format!("widget = \"{list}\"");
        assert_eq!(holds(&[&widget], FIRST), (first, soon), "{list}");
        let late = Some(moment(LATE));
        assert_eq!(holds(&[&widget], LATE), (late, None), "{list}");
    }
    let still = [
        "widget = \"search\"",
        "widget = \"html\", html = \"<p>a</p>\"",
    ];
    assert_eq!(holds(&still, FIRST), (None, None));
    let one = [still[0], "widget = \"archives\""];
    assert_eq!(holds(&one, FIRST), (first, soon));
}

#[test]
fn only_placed_widgets_are_prepared_in_one_span() {
    let widgets = [
        "widget = \"search\"",
        "widget = \"search\"",
        "widget = \"acme/shop:offers\"",
    ];
    let served = with_sidebar(site(), &widgets);
    let ((regions, _), captured) = capture(|_| prepared(&served, FIRST));
    // The same kind may be there twice; a plugin's has nothing without the plugin.
    let page = for_page(&regions, [&sidebar(), &LocationName::primary()], &[], None);
    assert_eq!(widgets_of(&page.value(), "sidebar").len(), 2);
    assert_eq!(widgets_of(&page.value(), "primary"), []);
    let spans: Vec<_> = captured
        .spans
        .iter()
        .map(|span| (span.name.as_str(), format!("{:?}", span.fields)))
        .collect();
    let fields = r#"{"regions": "1", "widgets": "3"}"#.to_owned();
    assert_eq!(spans, [("whisper.regions.prepare", fields)]);
    // Without any, nothing is looked for.
    served.index.left.store(0, Ordering::Relaxed);
    let none = Served {
        site: site().site,
        ..served
    };
    let ((regions, validity), captured) = capture(|_| prepared(&none, FIRST));
    assert_eq!((regions, validity), Default::default());
    assert_eq!(captured.spans.len(), 0);
}

#[test]
fn an_index_that_cannot_be_read_gives_no_widgets() {
    let toml = "[menus]\nm = [{ item = \"pages/about\" }]\n[regions]\nsidebar = [\
                { widget = \"recent-posts\", term = \"categories:gone\" }, \
                { widget = \"recent-posts\", dates = true }, { widget = \"categories\", counts = true }, \
                { widget = \"tag-cloud\" }, { widget = \"archives\", counts = true }, \
                { widget = \"menu\", menu = \"m\" }]\n";
    let served = placing(site(), toml);
    let mut reads = 0;
    loop {
        served.index.left.store(reads, Ordering::Relaxed);
        let visitors = Visitors::new(&served.index, moment(LATE));
        match prepare(&visitors, &served.site, &served.markup) {
            Ok(_) => break,
            Err(error) => assert_eq!(error, Nth::<AtomicUsize>::failure()),
        }
        reads += 1;
    }
    assert!(reads >= 20, "{reads}");
}
