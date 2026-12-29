//! What themes and plugins decide about a sitemap (specs/038-sitemaps-discovery FR-027, FR-030, FR-033,
//! research R4, R5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::Cell;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use application::content::Asked;
use application::discovery::{SiteFilters, SitemapContent as _, SitemapFilters, resting};
use application::extensions::{
    EventBus, Filtering as _, Invocation, Keys, LoadPorts, LoadedExtensions, LookupRefusal,
    NoReading, Reading as _, Registered, Unanswered, endpoint_table, load_installed,
};
use application::index::IndexError;
use application::serving::ReadApart;
use domain::content::{ContentId, ContentKind};
use domain::discovery::{Addition, Answered, NotAdded};
use domain::extension::{Capability, Ending, Event, EventName, Need, PluginOrder};
use domain::policy::{ExtensionId, Grants};
use testkit::fakes::{
    FakeExtensionStates, FakeFilter, FakeFilters, FakeInsertionMarkup, FakeKeptSnippets,
    FakeMetrics, FakePackageFiles, FakeSandbox, proposing,
};
use testkit::packages::{Package, modules};

use crate::history::published;
use crate::nth::Nth;
use crate::served::{Served, id};
use crate::sitemap_write::{Site, file, posts};
use crate::support::packages::{Shop, extension, module, policy, signed};
use crate::themed::{now, post, says, site_at, themed};

const NOTHING: &str = "[sitemap]\nauthors = false\n";

/// A site with `count` pages `p0`, `p1`, and so on, decided about by `filters`.
fn pages(count: usize, filters: FakeFilters) -> Site {
    let files: Vec<_> = (0..count)
        .map(|n| file(&format!("pages/p{n}"), published("", "x\n")))
        .collect();
    let mut site = Site::new(NOTHING, &files);
    site.filters = filters;
    site
}

fn leaving(addresses: &[&str]) -> FakeFilter {
    FakeFilter::default().leaving_out(addresses)
}

#[test]
fn each_is_asked_only_about_what_the_one_before_it_left() {
    let filters = FakeFilters::default()
        .with("acme/one", leaving(&["/p1/"]))
        .with("acme/two", leaving(&["/p1/", "/p3/"]));
    let site = pages(4, filters);
    let written = site.write(now());
    assert_eq!(written.made.entries, 3);
    assert_eq!(site.addresses(now()), ["/", "/p0/", "/p2/"]);
    let first = &site.filters.entries_asked("acme/one")[..5];
    assert_eq!(first, ["/", "/p0/", "/p1/", "/p2/", "/p3/"]);
    let second = &site.filters.entries_asked("acme/two")[..4];
    assert_eq!(second, ["/", "/p0/", "/p2/", "/p3/"]);
    let left_out = written.decided.values().map(|one| one.left_out);
    assert_eq!(left_out.collect::<Vec<_>>(), [1, 1]);
    // An item comes with its entry; the front page of this site shows none.
    let (_, _, items) = &site.filters.questions()[0];
    let expected = (0..4).map(|n| Some(id(ContentKind::Page, &format!("p{n}"))));
    let expected: Vec<_> = std::iter::once(None).chain(expected).collect();
    assert_eq!(*items, expected);
}

/// How many entries come together is the choice of the host, so nobody fails for that.
#[test]
fn one_for_which_it_is_too_much_is_asked_about_fewer() {
    let sizes = |most: usize| {
        let filter = leaving(&["/p1/", "/p38/"]).at_most(most);
        let site = pages(44, FakeFilters::default().with("acme/slow", filter));
        let written = site.write(now());
        let questions = site.filters.questions();
        let asked: Vec<_> = questions.iter().map(|(_, _, items)| items.len()).collect();
        (asked, written.made.entries, written.made.without)
    };
    let without = |entries| (entries, Vec::new());
    let (asked, entries, failed) = sizes(5);
    assert_eq!((entries, failed), without(43));
    assert_eq!(asked, [20, 5, 5, 5, 5, 5, 5, 5, 5, 5]);
    let (asked, entries, failed) = sizes(1);
    assert_eq!((entries, failed), without(43));
    assert_eq!(asked[..5], [20, 5, 1, 1, 1]);
    // A single entry is as little as there is.
    let (asked, entries, failed) = sizes(0);
    let reason = "it was asked too much".to_owned();
    assert_eq!(
        (entries, failed),
        (45, vec![(extension("acme/slow"), reason)])
    );
    assert_eq!(asked, [20, 5, 1]);
}

#[test]
fn the_front_page_stays_whatever_anyone_says() {
    let filters = FakeFilters::default().with("acme/all", leaving(&["*"]));
    let site = pages(45, filters);
    let written = site.write(now());
    assert_eq!(site.addresses(now()), ["/"]);
    let decided = &written.decided[&extension("acme/all")];
    assert_eq!(decided.left_out, 45);
    // Twenty at a time.
    let sizes: Vec<_> = site
        .filters
        .questions()
        .iter()
        .map(|one| one.2.len())
        .collect();
    assert_eq!(sizes[..3], [20, 20, 6]);
}

#[test]
fn many_files_have_what_is_left_and_what_is_added() {
    let adds = FakeFilter::default().adding(&["/shop/"], false);
    let filters = FakeFilters::default()
        .with("acme/adds", adds)
        .with("acme/some", leaving(&["/2000/01/02/p0001/"]));
    let mut site = Site::new(NOTHING, &posts(2_500));
    site.filters = filters;
    let files = site.files(now());
    let all: String = files.values().cloned().collect();
    assert!(!all.contains("/p0001/") && all.contains("/p0002/"));
    assert!(files["sitemap-site-1.xml"].contains("https://example.com/shop/"));
}

/// The decisions about what `filter` adds, and the addresses of the sitemap then.
fn added(filters: FakeFilters) -> (Vec<(String, NotAdded)>, Vec<String>) {
    let site = pages(0, filters);
    let written = site.write(now());
    let all = written.decided.into_values().flat_map(|one| one.not_added);
    (all.collect(), site.addresses(now()))
}

#[test]
fn what_is_added_is_there_once_and_can_be_left_out() {
    let long = format!("/{}/", "x".repeat(2_050));
    let first = FakeFilter::default()
        .adding(&["/shop/", "/no/"], true)
        .adding(&["/shop/", "/own/", &long], true)
        .adding(&[], true)
        .adding(&["/never/"], false);
    let second = leaving(&["/own/"]).adding(&["/shop/", "/more/"], false);
    let filters = FakeFilters::default()
        .with("acme/one", first)
        .with("acme/two", second)
        .refusing("/no/", NotAdded::Nothing);
    let (refused, addresses) = added(filters);
    let expected = [
        ("/no/", NotAdded::Nothing),
        ("/shop/", NotAdded::Twice),
        (&long, NotAdded::TooLong),
        ("/shop/", NotAdded::Twice),
    ];
    let expected = expected.map(|(address, reason)| (address.to_owned(), reason));
    assert_eq!(refused, expected);
    assert_eq!(addresses, ["/", "/shop/", "/more/"]);
}

#[test]
fn an_extension_adds_at_most_ten_thousand() {
    let names: Vec<String> = (0..10_500).map(|n| format!("/a{n}/")).collect();
    let mut filter = FakeFilter::default();
    // The eleventh is not asked for, and the tenth has too many.
    for part in [&names[..700], &names[700..1_600]]
        .into_iter()
        .chain(names[1_600..].chunks(1_000))
    {
        let part: Vec<_> = part.iter().map(String::as_str).collect();
        filter = filter.adding(&part, true);
    }
    let filters = FakeFilters::default().with("acme/many", filter);
    let site = pages(0, filters);
    let written = site.write(now());
    let decided = &written.decided[&extension("acme/many")];
    assert_eq!((decided.added, written.made.entries), (10_000, 10_001));
    let too_many = decided.not_added.iter();
    assert!(too_many.clone().all(|(_, why)| *why == NotAdded::TooMany));
    assert_eq!(too_many.count(), 500);
}

/// How often `id` was asked since `site` was written `before` times.
fn asked(site: &Site, id: &str) -> usize {
    let questions = site.filters.questions();
    questions
        .iter()
        .filter(|one| one.0 == extension(id))
        .count()
}

#[test]
fn a_filter_that_fails_has_no_part_in_the_sitemap() {
    let others = || {
        FakeFilters::default().with(
            "acme/kind",
            leaving(&["/p2/", "/two/"]).adding(&["/two/"], false),
        )
    };
    let bad = || {
        leaving(&["/p2/", "/p30/", "/shop/"])
            .adding(&["/shop/"], true)
            .adding(&["/two/"], false)
    };
    let without = pages(40, others()).addresses(now());
    let with = pages(40, others().with("acme/bad", bad())).addresses(now());
    assert_ne!(with, without);
    // It is asked twice what to add, and three times about 43 entries.
    for answers in 0..5 {
        for last in [true, false] {
            let failing = bad().failing_after(answers);
            let filters = if last {
                others().with("acme/bad", failing)
            } else {
                let (first, others) = (FakeFilters::default(), leaving(&["/p2/", "/two/"]));
                first
                    .with("acme/bad", failing)
                    .with("acme/kind", others.adding(&["/two/"], false))
            };
            let site = pages(40, filters);
            let written = site.write(now());
            let failed = (extension("acme/bad"), "it was told to fail".to_owned());
            assert_eq!(written.made.without, [failed]);
            assert_eq!(asked(&site, "acme/bad"), answers + 1);
            assert!(!written.decided.contains_key(&extension("acme/bad")));
            let files = site.store.sitemap_files();
            let found = crate::sitemap_write::listed(&files["sitemap.xml"]);
            assert_eq!(found, without, "{answers}, {last}");
        }
    }
    // Two that fail.
    let filters = others()
        .with("acme/bad", bad().failing_after(1))
        .with("acme/worse", leaving(&["*"]).failing_after(1));
    let site = pages(40, filters);
    let written = site.write(now());
    assert_eq!(written.made.without.len(), 2);
    let files = site.store.sitemap_files();
    let found = crate::sitemap_write::listed(&files["sitemap.xml"]);
    assert_eq!(found, without);
}

#[test]
fn nothing_is_written_when_the_index_cannot_be_read_or_written() {
    let filters = || {
        let adds = leaving(&["/p1/"]).adding(&["/shop/"], false);
        FakeFilters::default().with("acme/adds", adds)
    };
    let damaged = |failed| {
        assert!(
            matches!(failed, Err(IndexError::Damaged { .. })),
            "{failed:?}"
        );
    };
    damaged(pages(2, filters().unreadable()).try_write(usize::MAX));
    let mut reads = 0;
    while let failed @ Err(_) = pages(2, filters()).try_write(reads) {
        damaged(failed);
        reads += 1;
    }
    assert!(reads > 5, "{reads}");
    // The entry that is added is the one that is too much for a single file.
    let mut site = Site::new(NOTHING, &posts(1_999));
    site.filters = filters();
    site.store = site.store.failing_sitemap_after(0);
    let failed = site.try_write(usize::MAX);
    assert!(
        matches!(failed, Err(IndexError::Unwritable { .. })),
        "{failed:?}"
    );
}

#[test]
fn nobody_is_asked_about_what_is_hidden() {
    let draft = published("", "x\n").replace("published", "draft");
    let later = published("date = 2027-01-01T00:00:00Z", "x\n");
    let mut site = Site::new(
        "",
        &[
            file("pages/seen", published("", "x\n")),
            file("pages/secret-draft", draft),
            file("posts/secret-later", later),
        ],
    );
    site.filters = FakeFilters::default().with("acme/all", leaving(&[]));
    site.write(now());
    let questions = format!("{:?}", site.filters.questions());
    assert!(questions.contains("/seen/") && !questions.contains("secret"));
}

type Bus =
    EventBus<FakeSandbox, FakeExtensionStates, FakeMetrics, FakeInsertionMarkup, FakeKeptSnippets>;

const BOTH: [&str; 2] = ["sitemap.entries", "sitemap.additions"];

/// The theme `acme/plain` and the plugins `acme/before` and `acme/zero`, which all handle both events,
/// and `acme/denied`, which may not.
fn loaded() -> LoadedExtensions<Vec<u8>> {
    let plugins = ["acme/before", "acme/denied", "acme/zero"];
    let files = FakePackageFiles::default();
    let guiding = |package: Package| {
        package
            .subscribing(&BOTH)
            .requesting(Capability::Log, Need::Optional)
            .requesting(Capability::GuideCrawlers, Need::Optional)
            .requesting(Capability::ReadContent, Need::Optional)
            .manifest_with("\"^0.3\"", "\"^0.3.15\"")
    };
    let theme = guiding(Package::theme("acme/plain", "1.0.0"));
    let theme = theme.with("module.wasm", &module("acme/plain"));
    let files = signed(theme).add_to(files, Path::new("/x/acme/plain"));
    let files = plugins.iter().fold(files, |files, id| {
        let plugin = guiding(Package::plugin(id, "1.0.0")).with("module.wasm", &module(id));
        let plugin = if *id == "acme/zero" {
            plugin
                .requesting(Capability::ServeEndpoints, Need::Required)
                .stating(
                    "[endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\
                     [endpoints.paid]\nmethod = \"POST\"\npath = \"paid\"\n",
                )
        } else {
            plugin
        };
        signed(plugin).add_to(files, &Path::new("/x").join(id))
    });
    let mut shop = Shop::new(files);
    let events = modules::echoing_shape();
    for (id, mut shape) in [
        ("acme/plain", modules::answering_shape()),
        ("acme/zero", modules::replying_shape()),
        ("acme/before", events.clone()),
        ("acme/denied", events.clone()),
    ] {
        shape.exports.extend(events.exports.clone());
        shape.exports.sort_by(|one, other| one.0.cmp(&other.0));
        shape.exports.dedup();
        shop.modules = shop.modules.shaping(&module(id), shape);
    }
    let grants = plugins.iter().chain(&["acme/plain"]).map(|id| {
        let mut granted = vec![Capability::Log, Capability::ReadContent];
        if *id != "acme/denied" {
            granted.push(Capability::GuideCrawlers);
        }
        if *id == "acme/zero" {
            granted.push(Capability::ServeEndpoints);
        }
        Grants::new(extension(id), granted).unwrap()
    });
    let policy = policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap();
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let theme = extension("acme/plain");
    let order = (Some(&theme), &PluginOrder::default());
    let loaded = load_installed(&ports, Path::new("/x"), &policy, order).without_templates();
    assert!(loaded.refused.is_empty(), "{:?}", loaded.refused);
    loaded
}

/// A bus for these extensions, whose decisions about the sitemap `sandbox` makes.
fn bus(sandbox: FakeSandbox) -> Bus {
    let extensions = loaded();
    let table = endpoint_table(&extensions);
    EventBus::new(
        FakeSandbox::default(),
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        extensions,
        proposing("https://example.com/", None).unwrap(),
    )
    .with_endpoints(
        FakeSandbox::default(),
        Registered::new(table, Keys::default()),
    )
    .with_sitemap(sandbox)
}

fn names(ids: &[ExtensionId]) -> Vec<String> {
    ids.iter().map(ExtensionId::to_string).collect()
}

#[test]
fn plugins_are_asked_in_their_order_and_the_theme_last() {
    let bus = bus(FakeSandbox::default());
    for event in EventName::OF_THEMES {
        let filters = bus.filters(event);
        assert_eq!(names(&filters), ["acme/before", "acme/zero", "acme/plain"]);
    }
    // A bus that is not told where to ask them asks nobody.
    let none = crate::proposal_events::bus_with(
        &[],
        FakeSandbox::default(),
        None,
        application::proposals::Mode::Serving,
    );
    assert_eq!(none.filters(EventName::SitemapEntries), []);
    let nobody = none.filter(&extension("acme/zero"), &Event::additions(0), 0, &NoReading);
    assert_eq!(
        nobody.unwrap_err().reason,
        "it is not asked about the sitemap"
    );
}

/// What `acme/before` decides about two entries when its handler gives `results`.
fn decided(event: &Event, results: Vec<Invocation>) -> Result<Answered, Unanswered> {
    let sandbox = FakeSandbox::default().running(&module("acme/before"), results);
    let bus = bus(sandbox);
    let decided = bus.filter(&extension("acme/before"), event, 2, &NoReading);
    // It never takes a place of another handler.
    assert_eq!(bus.sandbox().calls(), []);
    decided
}

#[test]
fn an_answer_is_checked_and_a_failure_says_why() {
    let entries = &Event::entries(&[], "").0;
    let ended = |ending| vec![Invocation::ended(ending)];
    let nothing = decided(entries, ended(Ending::Completed));
    assert_eq!(nothing, Ok(Answered::LeaveOut(vec![])));
    let second = decided(entries, vec![says(r#"{"leave_out":[1]}"#)]);
    assert_eq!(second, Ok(Answered::LeaveOut(vec![1])));
    let adds = r#"{"add":[{"address":"/shop/"}]}"#;
    let addition = Addition {
        address: "/shop/".to_owned(),
        changed: None,
    };
    assert_eq!(
        decided(&Event::additions(0), vec![says(adds)]),
        Ok(Answered::Add {
            addresses: vec![addition],
            more: false
        })
    );
    let why = |results| decided(entries, results).unwrap_err().reason;
    assert!(why(vec![says(r#"{"leave_out":[2]}"#)]).contains("`leave_out`"));
    assert!(why(vec![says(adds)]).contains("a field that it may not have"));
    let fault = Ending::Fault {
        reason: "unreachable".to_owned(),
    };
    assert_eq!(why(ended(fault)), "unreachable");
    assert_eq!(
        why(ended(Ending::OutOfTime)),
        "it took longer than an extension may at a time"
    );
    assert_eq!(
        why(ended(Ending::OutOfWork)),
        "it did more work than an extension may at a time"
    );
    // That there is no place is nobody's fault.
    let busy = Invocation::ended(Ending::Busy);
    let after = vec![busy.clone(), busy, says(r#"{"leave_out":[0]}"#)];
    assert_eq!(decided(entries, after), Ok(Answered::LeaveOut(vec![0])));
}

#[test]
fn a_filter_in_quarantine_is_not_asked() {
    let failing = [Invocation::ended(Ending::OutOfWork)];
    let bus = bus(FakeSandbox::default().running(&module("acme/before"), failing));
    let ask = || {
        bus.filter(
            &extension("acme/before"),
            &Event::additions(0),
            0,
            &NoReading,
        )
    };
    let quarantined = (0..20).find_map(|_| {
        let why = ask().unwrap_err().reason;
        why.contains("quarantine").then_some(why)
    });
    assert!(quarantined.is_some());
}

/// A site at `base` with two posts and a draft, whose theme has the routes `GET /shop/` and
/// `GET /blog/own/{name}/`.
fn shop(base: &str) -> Served {
    let hidden = post("Hidden", 3, "", "Secret\n").replace("published", "draft");
    let files = [
        (
            "content/posts/red.md",
            post("Red", 2, "tags = [\"sea\"]", "Red *boat*\n"),
        ),
        ("content/posts/blue.md", post("Blue", 4, "", "Blue\n")),
        ("content/posts/hidden.md", hidden),
        ("content/pages/about.md", published("", "Us\n")),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let routes = ["GET fallback", "GET /shop/", "GET /own/{name}/"];
    themed(site_at(base, &files), &routes, FakeSandbox::default())
}

/// What becomes of each of `addresses`, that an extension adds to the sitemap of the site at `base`.
fn becomes(base: &str, addresses: &[&str]) -> String {
    let (served, bus) = (shop(base), bus(FakeSandbox::default()));
    let mut text = String::new();
    for address in addresses {
        let found = ReadApart {
            served: &served,
            index: &served.index,
        }
        .addable(address, now(), bus.endpoint_table());
        let _ = match found.unwrap() {
            Ok(address) => writeln!(text, "{address}"),
            Err(reason) => writeln!(text, "{address}: {reason:?}"),
        };
    }
    text
}

#[test]
fn only_what_visitors_find_and_the_sitemap_does_not_have_can_be_added() {
    let addresses = [
        "/shop/",
        "/Shop",
        "/own/sails/",
        "/2026/",
        "/2026/01/",
        "/_whisper/plugins/acme/zero/events.ics",
        "/2026",
        "/2026/01/02/red/",
        "/2026/01/03/hidden/",
        "/no/",
        "/",
        "/about/",
        "/tag/sea/",
        "/author/ana/",
        "/search/",
        "/feed/",
        "/robots.txt",
        "/sitemap.xml",
        "/_whisper/plugins/acme/zero/paid",
        "/_whisper/health",
        "/shop/?page=2",
        "/shop/#top",
        "shop/",
        "//example.org/shop/",
        "https://example.org/shop/",
        "/a b/",
        "/%zz/",
        "",
    ];
    assert_eq!(
        becomes("https://example.com/", &addresses),
        "https://example.com/shop/
https://example.com/shop/
https://example.com/own/sails/
https://example.com/2026/
https://example.com/2026/01/
https://example.com/_whisper/plugins/acme/zero/events.ics
/2026: Unfit
/2026/01/02/red/: Own
/2026/01/03/hidden/: Nothing
/no/: Nothing
/: Own
/about/: Own
/tag/sea/: Own
/author/ana/: Own
/search/: Unfit
/feed/: Unfit
/robots.txt: Unfit
/sitemap.xml: Unfit
/_whisper/plugins/acme/zero/paid: Nothing
/_whisper/health: Nothing
/shop/?page=2: NoAddress
/shop/#top: NoAddress
shop/: NoAddress
//example.org/shop/: NoAddress
https://example.org/shop/: NoAddress
/a b/: NoAddress
/%zz/: NoAddress
: NoAddress
"
    );
    // A site with a path in its address has nothing above it.
    let addresses = [
        "/blog/shop/",
        "/shop/",
        "/_whisper/plugins/acme/zero/events.ics",
    ];
    assert_eq!(
        becomes("https://example.com/blog/", &addresses),
        "https://example.com/blog/shop/
/shop/: NoAddress
/_whisper/plugins/acme/zero/events.ics: NoAddress
"
    );
    let mut damaged = shop("https://example.com/");
    let nobody = bus(FakeSandbox::default());
    damaged.index = Nth::failing(damaged.index.index, 0);
    let failed = ReadApart {
        served: &damaged,
        index: &damaged.index,
    }
    .addable("/shop/", now(), nobody.endpoint_table());
    assert_eq!(failed, Err(Nth::<()>::failure()));
}

#[test]
fn a_filter_reads_the_items_of_its_entries_and_more_than_a_page() {
    let served = shop("https://example.com/");
    let items: [Option<ContentId>; 2] = [None, Some(id(ContentKind::Post, "red"))];
    let content = ReadApart {
        served: &served,
        index: &served.index,
    };
    let reading = content.reading_of(&items, now());
    let mut asked = Asked::during(domain::extension::Phase::Sitemap);
    let mut find = |lookup: &str| reading.look_up(lookup.as_bytes(), true, &mut asked);
    let red = find(r#"{"shown":{"entry":1},"text":true}"#).unwrap();
    assert!(red.contains(r#""title":"Red""#) && red.contains(r#""text":"Red *boat*""#));
    for none in [
        r#"{"shown":{"entry":0}}"#,
        r#"{"shown":{"entry":2}}"#,
        r#"{"shown":{}}"#,
        r#"{"menu":"primary"}"#,
    ] {
        assert_eq!(find(none).unwrap(), "null", "{none}");
    }
    let html = find(r#"{"shown":{"entry":1},"body":true}"#);
    assert!(matches!(html, Err(LookupRefusal::Bad(_))));
    for number in 5..100 {
        assert!(find(r#"{"item":"/about/"}"#).is_ok(), "{number}");
    }
    assert_eq!(find(r#"{"item":"/about/"}"#), Err(LookupRefusal::Enough));
}

#[test]
fn a_site_asks_its_extensions_and_rests_after_each_call() {
    let served = shop("https://example.com/");
    let before = module("acme/before");
    let sandbox = FakeSandbox::default()
        .asking(&before, &[r#"{"shown":{"entry":0}}"#])
        .running(&before, [says(r#"{"leave_out":[0]}"#)]);
    let bus = bus(sandbox);
    let rested = Cell::new(0);
    let content = ReadApart {
        served: &served,
        index: &served.index,
    };
    let filters = SiteFilters {
        calls: &bus,
        site: &content,
        rest: |_: Duration| rested.set(rested.get() + 1),
    };
    let asked = filters.asked(EventName::SitemapEntries);
    assert_eq!(asked.len(), 3);
    let (event, _) = Event::entries(&[], "");
    let items = [Some(id(ContentKind::Post, "red"))];
    let decided = filters.ask(&asked[0], &event, &items, now());
    assert_eq!(decided, Ok(Answered::LeaveOut(vec![0])));
    assert_eq!(rested.get(), 1);
    let found = filters.find("/shop/", now()).unwrap();
    assert_eq!(found, Ok("https://example.com/shop/".to_owned()));
}

#[test]
fn only_a_single_processor_rests_for_as_long_as_a_call_took() {
    let took = Duration::from_millis(3);
    for (processors, expected) in [(1, took), (2, Duration::ZERO), (16, Duration::ZERO)] {
        let slept = Cell::new(None);
        resting(processors, |time| slept.set(Some(time)))(took);
        assert_eq!(slept.get(), Some(expected), "{processors}");
    }
}

/// One that has given as many as it may is not asked for more, though it has more.
#[test]
fn an_extension_with_ten_thousand_is_not_asked_again() {
    let names: Vec<String> = (0..10_000).map(|n| format!("/a{n}/")).collect();
    let filter = names
        .chunks(1_000)
        .fold(FakeFilter::default(), |filter, part| {
            let part: Vec<_> = part.iter().map(String::as_str).collect();
            filter.adding(&part, true)
        });
    let site = pages(0, FakeFilters::default().with("acme/many", filter));
    let written = site.write(now());
    assert_eq!(written.decided[&extension("acme/many")].added, 10_000);
    assert_eq!(asked(&site, "acme/many"), 10);
}

/// The first of what was added can be left out as any other.
#[test]
fn the_first_that_is_added_can_be_left_out() {
    let first = FakeFilter::default().adding(&["/shop/", "/own/"], false);
    let filters = FakeFilters::default()
        .with("acme/one", first)
        .with("acme/two", leaving(&["/shop/"]));
    assert_eq!(added(filters).1, ["/", "/own/"]);
}

/// Whoever decides is told how many items an archive has.
#[test]
fn an_archive_has_the_number_of_its_items() {
    let tagged = |name: &str| {
        let text = post(name, 1, "tags = [\"rust\"]", "x\n");
        file(&format!("posts/{name}"), text)
    };
    let mut site = Site::new("", &[tagged("one"), tagged("two")]);
    site.filters = FakeFilters::default().with("acme/one", leaving(&[]));
    site.write(now());
    let told: String = { site.filters.questions().into_iter() }
        .map(|(_, event, _)| event.data().to_owned())
        .collect();
    for address in ["/tag/rust/", "/author/ana/"] {
        let (_, entry) = told
            .split_once(&format!("\"address\":\"{address}\""))
            .unwrap();
        let (entry, _) = entry.split_once('}').unwrap();
        assert!(entry.contains("\"items\":2"), "{entry}");
    }
}
