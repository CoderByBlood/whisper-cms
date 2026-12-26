//! Contract tests of preparing menus: what visitors see of each target, and how long
//! (specs/034-navigation-menus research R2, R3, contracts/library-api.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use application::configuration::{SourceFile, validate_site};
use application::menus::{KeptMenus, prepare};
use application::visibility::Visitors;
use domain::menu::{LocationName, Menus};
use domain::template::Value;
use jiff::Timestamp;
use testkit::packages::document;
use testkit::telemetry::capture;

use crate::history::published;
use crate::nth::Nth;
use crate::served::Served;
use crate::support;
use crate::themed::{SETTINGS, post, site_with};

/// The menus of a site with the types and taxonomies of [`SETTINGS`], whose settings end with `toml`.
pub fn menus(toml: &str) -> Menus {
    let site = "schema = 1\n[site]\ntitle = \"T\"\nbase_address = \"https://example.com/\"\n";
    let site = format!("{site}[environments]\nproduction = \"main\"\n{SETTINGS}{toml}");
    let file = SourceFile {
        path: PathBuf::from(support::site()),
        root: document(&site),
    };
    validate_site(&file).unwrap().menus().clone()
}

/// The `entries` as the menu of the location `primary`.
pub fn primary(entries: &str) -> Menus {
    let toml = format!("[menus]\nmain = [{entries}]\n[menu_locations]\nprimary = \"main\"\n");
    menus(&toml)
}

/// `served` with `menus`.
pub fn with_menus(mut served: Served, menus: Menus) -> Served {
    served.site = served.site.with_menus(menus);
    served
}

/// The entries of `list`, a line for each: `-` for each level below the top, `*` when it is current, `+` when it
/// is above the current one, its label, and its address.
pub fn lines(list: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    add(list, 0, &mut lines);
    lines
}

fn add(list: &Value, depth: usize, lines: &mut Vec<String>) {
    for entry in list.entries() {
        let is = |name| entry.part(name) == Some(&Value::Bool(true));
        let marks = "*".repeat(is("current").into()) + &"+".repeat(is("above_current").into());
        let text = |name| entry.part(name).and_then(Value::written).unwrap_or("none");
        let (label, address) = (text("label"), text("address"));
        lines.push(format!("{}{marks}{label} {address}", "-".repeat(depth)));
        add(entry.part("below").unwrap(), depth + 1, lines);
    }
}

/// The one category of a site.
pub const BOATS: &str = "[[terms]]\npath = \"empty\"\nname = \"empty\"\n[[terms]]\npath = \"boats\"\nname = \"boats\"\n";

const FIRST: &str = "2026-06-01T00:00:00Z";
const SOON: &str = "2026-06-10T00:00:00Z";
const LATE: &str = "2026-06-20T00:00:00Z";

fn moment(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A page with `title` and `fields`.
fn page(title: &str, fields: &str) -> String {
    published(fields, "Text\n").replace("title = \"T\"", &format!("title = \"{title}\""))
}

fn from(date: &str) -> String {
    format!("date = {date}")
}

/// A site whose settings begin with those of `front`.
fn site(front: &str) -> Served {
    let first = crate::history::SITE.to_owned() + front;
    let draft = |text: String| text.replace("published", "draft");
    site_with(
        &first,
        "",
        &[
            (
                "content/posts/a.md",
                &post(
                    "A post",
                    2,
                    "categories = [\"boats\"]\ntags = [\"open\"]",
                    "Hi\n",
                ),
            ),
            ("content/taxonomies/categories.toml", BOATS),
            ("content/pages/welcome.md", &page("Welcome", &from(SOON))),
            ("content/pages/news.md", &page("News", &from(LATE))),
            ("content/pages/about.md", &page("About & us", "")),
            ("content/pages/team.md", &page("Team", "parent = \"about\"")),
            ("content/pages/plans.md", &draft(page("Plans", ""))),
            ("content/pages/next.md", &page("Next", "parent = \"plans\"")),
            (
                "content/posts/b.md",
                &draft(post("B", 4, "tags = [\"secret\"]", "No\n")),
            ),
            ("content/recipes/soup.md", &post("Soup", 3, "", "Hot\n")),
        ],
    )
}

fn prepared(served: &Served, at: &str) -> KeptMenus {
    prepare(&Visitors::new(&served.index, moment(at)), &served.site).unwrap()
}

/// What visitors see of the menu for `primary` at `at`.
fn seen(served: &Served, at: &str) -> Vec<String> {
    let kept = prepared(served, at);
    let primary = LocationName::new("primary").unwrap();
    lines(kept.menus.at(&primary).unwrap().entries())
}

/// The first and the last moment at which the menus are those of `at`.
fn holds(served: &Served, at: &str) -> (Option<Timestamp>, Option<Timestamp>) {
    let validity = prepared(served, at).validity;
    (validity.from, validity.until)
}

const FRONT: &str = "[front_page]\npage = \"welcome\"\nposts = \"news\"\n";

#[test]
fn each_kind_of_target_has_its_address_and_name() {
    for (entry, expected) in [
        ("{front_page = true}", vec!["Example /"]),
        ("{item = \"pages/about\"}", vec!["About & us /about/"]),
        ("{item = \"pages/team\"}", vec!["Team /about/team/"]),
        ("{item = \"posts/a\"}", vec!["A post /2026/01/02/a/"]),
        ("{item = \"recipes/soup\"}", vec!["Soup /recipes/soup/"]),
        ("{item = \"pages/plans\"}", vec![]),
        ("{item = \"pages/next\"}", vec![]),
        ("{item = \"pages/welcome\"}", vec![]),
        ("{item = \"pages/gone\"}", vec![]),
        (
            "{term = \"categories:boats\"}",
            vec!["boats /category/boats/"],
        ),
        ("{term = \"topics:gone\"}", vec![]),
        ("{listing = \"posts\"}", vec!["Posts /"]),
        ("{listing = \"recipes\"}", vec!["Recipes /recipes/"]),
        // None of them is there, and so the address answers 404.
        ("{listing = \"docs\"}", vec![]),
        (
            "{term = \"categories:empty\"}",
            vec!["empty /category/empty/"],
        ),
        ("{term = \"tags:open\"}", vec!["open /tag/open/"]),
        // Only a draft has it.
        ("{term = \"tags:secret\"}", vec![]),
        (
            "{address = \"/x?a=1#b\", label = \"X\"}",
            vec!["X /x?a=1#b"],
        ),
        (
            "{label = \"H\", below = [{item = \"pages/plans\"}]}",
            vec![],
        ),
        (
            "{label = \"H\", below = [{item = \"pages/about\", label = \"Us\"}]}",
            vec!["H none", "-Us /about/"],
        ),
    ] {
        let served = with_menus(site(""), primary(entry));
        assert_eq!(seen(&served, FIRST), expected, "{entry}");
    }
}

#[test]
fn addresses_are_below_the_path_of_the_base_address() {
    let first = crate::history::SITE.replace("example.com/", "example.com/blog/");
    let served = site_with(
        &first,
        "",
        &[("content/pages/about.md", &page("About", ""))],
    );
    let entries =
        "{front_page = true}, {item = \"pages/about\"}, {address = \"/x\", label = \"X\"}";
    let served = with_menus(served, primary(entries));
    let expected = ["Example /blog/", "About /blog/about/", "X /x"];
    assert_eq!(seen(&served, FIRST), expected);
}

#[test]
fn the_listing_of_the_posts_follows_the_front_page_and_the_posts_page() {
    let entries = "{listing = \"posts\"}, {item = \"pages/welcome\"}, {item = \"pages/news\"}";
    let served = with_menus(site(FRONT), primary(entries));
    assert_eq!(seen(&served, FIRST), ["Posts /"]);
    // Between them, only the front page is there, and the posts are nowhere.
    assert_eq!(seen(&served, SOON), ["Welcome /"]);
    assert_eq!(
        seen(&served, LATE),
        ["Posts /news/", "Welcome /", "News /news/"]
    );
}

#[test]
fn menus_hold_until_the_next_of_their_targets_appears() {
    let (soon, late) = (Some(moment(SOON)), Some(moment(LATE)));
    let of = |entries: &str, front: &str| with_menus(site(front), primary(entries));
    // Of these, none ever changes, though others on the site do.
    let still = "{item = \"pages/about\"}, {item = \"pages/plans\"}, {item = \"pages/gone\"}, \
                 {term = \"categories:boats\"}, {front_page = true}";
    assert_eq!(holds(&of(still, FRONT), FIRST), (None, None));
    let pages = "{item = \"pages/welcome\"}, {item = \"pages/news\"}";
    let served = of(pages, "");
    assert_eq!(holds(&served, FIRST), (None, soon));
    assert_eq!(holds(&served, SOON), (soon, late));
    assert_eq!(holds(&served, LATE), (late, None));
    // The listing of the posts moves with the front page and the posts page.
    let served = of("{listing = \"posts\"}", FRONT);
    assert_eq!(holds(&served, FIRST), (None, soon));
    assert_eq!(holds(&served, SOON), (soon, late));
    assert_eq!(holds(&of("{listing = \"posts\"}", ""), FIRST), (None, None));
}

#[test]
fn what_needs_an_item_holds_until_one_may_appear() {
    let soon = Some(moment(SOON));
    let of = |entries: &str| with_menus(site(""), primary(entries));
    for missing in ["{listing = \"docs\"}", "{term = \"tags:secret\"}"] {
        assert_eq!(holds(&of(missing), FIRST), (None, soon), "{missing}");
        assert_eq!(holds(&of(missing), LATE), (None, None), "{missing}");
    }
    // Since when it is there is not looked for, and it stays.
    for there in ["{listing = \"recipes\"}", "{term = \"tags:open\"}"] {
        let first = Some(moment(FIRST));
        assert_eq!(holds(&of(there), FIRST), (first, None), "{there}");
    }
}

#[test]
fn only_assigned_menus_are_prepared_and_each_once() {
    let menus = menus(
        "[menus]\nmain = [{item = \"pages/about\"}]\nother = [{item = \"pages/news\"}]\n\
         [menu_locations]\nprimary = \"main\"\nfooter = \"main\"\n",
    );
    let served = with_menus(site(""), menus);
    let (kept, captured) = capture(|_| prepared(&served, FIRST));
    // The other menu would end sooner.
    assert_eq!(kept.validity.until, None);
    let at = |name: &str| kept.menus.at(&LocationName::new(name).unwrap());
    let (primary, footer) = (at("primary").unwrap(), at("footer").unwrap());
    assert!(std::ptr::eq(primary, footer));
    assert_eq!(at("side"), None);
    let spans: Vec<_> = captured
        .spans
        .iter()
        .map(|span| (span.name.as_str(), format!("{:?}", span.fields)))
        .collect();
    let fields = r#"{"entries": "1", "menus": "1"}"#.to_owned();
    assert_eq!(spans, [("whisper.menus.prepare", fields)]);
}

#[test]
fn an_index_that_cannot_be_read_gives_no_menus() {
    let entries = "{item = \"pages/about\"}, {term = \"topics:x\"}, {listing = \"posts\"}, {listing = \"docs\"}, \
                   {item = \"pages/about\"}";
    let served = with_menus(site(FRONT), primary(entries));
    let mut reads = 0;
    loop {
        served.index.left.store(reads, Ordering::Relaxed);
        let visitors = Visitors::new(&served.index, moment(LATE));
        match prepare(&visitors, &served.site) {
            Ok(_) => break,
            Err(error) => assert_eq!(error, Nth::<AtomicUsize>::failure()),
        }
        reads += 1;
    }
    // The item, the term, the two pages that decide where the posts are, and the listing itself.
    assert!(reads >= 5, "{reads}");
}
