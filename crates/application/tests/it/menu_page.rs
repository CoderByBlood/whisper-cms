//! Contract tests of the menus of a page: what templates get, and which entries are marked
//! (specs/034-navigation-menus contracts/host-interface.md, FR-013, FR-022).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use std::sync::Arc;
use std::sync::atomic::Ordering;

use application::extensions::{
    AnswerFacts, Invocation, LookupRefusal, NoReading, RequestFacts, RequestPhases,
};
use application::menus::{Here, PreparedMenu, for_page, prepare};
use application::proposals::{Mode, Proposing};
use application::serving::{Answer, AnswerError, Answers as _};
use application::visibility::Visitors;
use domain::address::Address;
use domain::menu::LocationName;
use domain::template::Value;
use testkit::fakes::{FakeSandbox, proposing};
use testkit::packages::Package;

use crate::history::published;
use crate::menu_prepare::{BOATS, lines, menus, primary, with_menus};
use crate::nth::Nth;
use crate::proposal_events::{Bus, bus_of, making};
use crate::proposal_trace::header;
use crate::served::themes;
use crate::served::{Served, ask};
use crate::themed::{PLAIN, activated, called, now, post, rendered, says, site, theme_module};

/// Two locations in a manifest.
const LOCATIONS: &str = "[templates.locations.primary]\ndescription = \"Above\"\n\
                         [templates.locations.footer]\ndescription = \"Below\"\n";

/// `served` through a theme whose manifest ends with `more`, whose handler gives `answers`.
fn through(mut served: Served, more: &str, answers: &[Invocation]) -> Served {
    let package = Package::theme(PLAIN, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.11\"")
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

/// A site with something of every kind, among it twelve posts of the category `boats`.
fn content() -> Served {
    let posts: Vec<_> = (1..=12)
        .map(|day| {
            let text = post(&format!("P{day}"), day, "categories = [\"boats\"]", "Hi\n");
            (format!("content/posts/p{day}.md"), text)
        })
        .collect();
    let about = published("", "Us\n");
    let team = published("parent = \"about\"", "We\n");
    let soup = post("Soup", 3, "", "Hot\n");
    let mut files = vec![
        ("content/taxonomies/categories.toml", BOATS),
        ("content/pages/about.md", about.as_str()),
        ("content/recipes/soup.md", soup.as_str()),
        ("content/pages/team.md", team.as_str()),
    ];
    let posts = posts.iter();
    files.extend(posts.map(|(path, text)| (path.as_str(), text.as_str())));
    site(&files)
}

/// The value `menus` that the template for `request` got.
fn given(served: &Served, request: &str) -> Option<Value> {
    let answer = ask(served, request, now()).unwrap();
    assert!(matches!(answer, Answer::Page(_)), "{request}: {answer:?}");
    rendered(served).1.part("menus").cloned()
}

/// The entries of the location `primary` on the page for `request`.
fn on(served: &Served, request: &str) -> Vec<String> {
    let menus = given(served, request).unwrap();
    lines(menus.part("primary").unwrap().part("entries").unwrap())
}

const PAGE: &str = r#"{"template":"post"}"#;

#[test]
fn a_template_gets_every_declared_location() {
    let entries = "{item = \"pages/about\", label = \"A <b>\", below = [{address = \"/x\", label = \"X\"}]}, \
                   {label = \"H\", below = [{front_page = true}]}";
    let served = with_menus(content(), primary(entries));
    let served = through(served, LOCATIONS, &[says(PAGE)]);
    let entry = |label: &str, address: Option<&str>, below: Vec<Value>| {
        let fields = [
            ("label", Value::text(label)),
            ("current", Value::Bool(false)),
            ("above_current", Value::Bool(false)),
            ("below", Value::list(below)),
        ];
        let address = address.map(|address| ("address", Value::text(address)));
        Value::fields(fields.into_iter().chain(address))
    };
    let location = |assigned, entries: Vec<Value>| {
        Value::fields([
            ("assigned", Value::Bool(assigned)),
            ("entries", Value::list(entries)),
        ])
    };
    let expected = Value::fields([
        (
            "primary",
            location(
                true,
                vec![
                    entry(
                        "A <b>",
                        Some("/about/"),
                        vec![entry("X", Some("/x"), vec![])],
                    ),
                    entry("H", None, vec![entry("Example", Some("/"), vec![])]),
                ],
            ),
        ),
        ("footer", location(false, vec![])),
    ]);
    assert_eq!(given(&served, "/about/team/"), Some(expected));
}

/// What the code of a theme that has `more` in its manifest is told of the request for `path`, and what each of
/// `lookups` gives it.
fn told(more: &str, path: &str, lookups: &[&str]) -> (String, Vec<Result<String, LookupRefusal>>) {
    let entries = "{item = \"pages/about\", below = [{address = \"/x\", label = \"X\"}]}, {front_page = true}";
    let answers = if path == "/feed/" { "news.xml" } else { "post" };
    let answers = says(&format!("{{\"template\":\"{answers}\"}}"));
    let mut served = through(with_menus(content(), primary(entries)), more, &[]);
    let sandbox = FakeSandbox::default().running(&theme_module(), [answers]);
    themes(&mut served).sandbox = sandbox.asking(&theme_module(), lookups);
    ask(&served, path, now()).unwrap();
    let (_, request, _) = called(&served);
    (request, served.themes.sandbox.replies())
}

/// FR-021.
#[test]
fn the_code_of_a_theme_knows_what_its_locations_have() {
    let menu = |name: &str| format!("{{\"menu\":\"{name}\"}}");
    let [above, below, side] = ["primary", "footer", "side"].map(menu);
    let lookups = [above.as_str(), below.as_str(), side.as_str()];
    let (request, replies) = told(LOCATIONS, "/about/", &lookups);
    let counts = r#""menus":{"footer":{"assigned":false,"entries":0},"primary":{"assigned":true,"entries":2}}"#;
    assert!(request.contains(counts), "{request}");
    let entries = concat!(
        r#"[{"above_current":false,"address":"/about/","below":[{"above_current":false,"address":"/x","#,
        r#""below":[],"current":false,"label":"X"}],"current":true,"label":"T"},"#,
        r#"{"above_current":false,"address":"/","below":[],"current":false,"label":"Example"}]"#,
    );
    let gives = |json: &str| Ok(json.to_owned());
    assert_eq!(replies, [gives(entries), gives("[]"), gives("null")]);
    // A theme without locations, and a feed, have none.
    for (more, path) in [("", "/about/"), (LOCATIONS, "/feed/")] {
        let (request, replies) = told(more, path, &lookups);
        assert!(!request.contains("menus"), "{request}");
        assert_eq!(replies, [gives("null"), gives("null"), gives("null")]);
    }
    // Each counts as one of the twenty.
    let (_, replies) = told(LOCATIONS, "/about/", &[below.as_str(); 21]);
    assert_eq!(replies.last(), Some(&Err(LookupRefusal::Enough)));
    assert_eq!(replies.iter().filter(|reply| reply.is_ok()).count(), 20);
}

#[test]
fn an_empty_menu_is_assigned_and_has_nothing() {
    let served = with_menus(content(), primary(""));
    let served = through(served, LOCATIONS, &[says(PAGE)]);
    let menus = given(&served, "/").unwrap();
    let primary = menus.part("primary").unwrap();
    assert_eq!(primary.part("assigned"), Some(&Value::Bool(true)));
    assert_eq!(primary.part("entries"), Some(&Value::list([])));
}

#[test]
fn a_menu_for_a_location_that_the_theme_lacks_is_not_told() {
    let menus = menus("[menus]\nm = []\n[menu_locations]\nside = \"m\"\n");
    let served = through(with_menus(content(), menus), LOCATIONS, &[says(PAGE)]);
    let given = given(&served, "/").unwrap();
    let names: Vec<_> = given.members().map(|(name, _)| name).collect();
    assert_eq!(names, ["footer", "primary"]);
}

#[test]
fn the_entry_of_each_kind_of_page_is_marked_and_those_above_it() {
    let entries = "{front_page = true}, {label = \"G\", below = [\
                   {item = \"pages/about\", below = [{item = \"pages/team\"}]}, \
                   {term = \"categories:boats\"}]}, \
                   {item = \"posts/p1\"}, {listing = \"recipes\"}, \
                   {address = \"/search\", label = \"S\"}, \
                   {address = \"/search/?q=a\", label = \"Q\"}, \
                   {address = \"/own/\", label = \"O\"}, \
                   {address = \"/nothing/\", label = \"N\"}, \
                   {address = \"/2026/\", label = \"Y\"}, \
                   {address = \"/about/#team\", label = \"T\"}";
    let served = with_menus(content(), primary(entries));
    let served = through(served, LOCATIONS, &[says(PAGE)]);
    for (request, marked) in [
        ("/", vec!["*Example /"]),
        ("/page/2/", vec!["*Example /"]),
        ("/about/", vec!["+G none", "-*T /about/"]),
        (
            "/about/team/",
            vec!["+G none", "-+T /about/", "--*T /about/team/"],
        ),
        (
            "/category/boats/",
            vec!["+G none", "-*boats /category/boats/"],
        ),
        (
            "/category/boats/page/2/",
            vec!["+G none", "-*boats /category/boats/"],
        ),
        // It is in the category, and yet does not mark it.
        ("/2026/01/01/p1/", vec!["*P1 /2026/01/01/p1/"]),
        ("/2026/01/02/p2/", vec![]),
        ("/recipes/", vec!["*Recipes /recipes/"]),
        ("/search/", vec!["*S /search"]),
        ("/search/?q=p", vec!["*S /search"]),
        ("/search/?q=a", vec!["*S /search", "*Q /search/?q=a"]),
        ("/own/", vec!["*O /own/"]),
        ("/2026/page/2/", vec!["*Y /2026/"]),
        ("/nothing/", vec![]),
    ] {
        let mut found = on(&served, request);
        found.retain(|line| line.contains(['*', '+']));
        assert_eq!(found, marked, "{request}");
    }
}

#[test]
fn what_is_the_same_on_every_page_is_shared() {
    let entries = "{item = \"pages/about\"}, \
                   {label = \"G\", below = [{item = \"pages/team\"}, {front_page = true}]}, \
                   {label = \"H\", below = [{front_page = true}]}";
    let served = with_menus(content(), primary(entries));
    let visitors = Visitors::new(&served.index, now());
    let kept = prepare(&visitors, &served.site).unwrap();
    let primary = LocationName::new("primary").unwrap();
    let whole = kept.menus.at(&primary).map(PreparedMenu::entries).unwrap();
    let page = |segments: &[&str]| {
        let key = Address::new(segments).unwrap().key();
        let here = Here {
            page: &key,
            query: None,
        };
        let menus = for_page(&kept.menus, [&primary], Some(here)).value();
        menus
            .part("primary")
            .and_then(|menu| menu.part("entries"))
            .cloned()
    };
    let same = |one: &Value, other: &Value| match (one, other) {
        (Value::List(one), Value::List(other)) => Arc::ptr_eq(one, other),
        (Value::Fields(one), Value::Fields(other)) => Arc::ptr_eq(one, other),
        _ => false,
    };
    assert!(same(&page(&["elsewhere"]).unwrap(), whole));
    let marked = page(&["about", "team"]).unwrap();
    let shared: Vec<bool> = marked
        .entries()
        .zip(whole.entries())
        .map(|(one, other)| same(one, other))
        .collect();
    assert_eq!(shared, [true, false, true]);
    let within = |list: &Value| list.part("1").unwrap().part("below").unwrap().clone();
    let (marked, whole) = (within(&marked), within(whole));
    assert!(!same(marked.part("0").unwrap(), whole.part("0").unwrap()));
    assert!(same(marked.part("1").unwrap(), whole.part("1").unwrap()));
}

#[test]
fn while_the_menus_hold_nothing_is_read_for_them() {
    let of = |entries: &str| {
        let served = with_menus(content(), primary(entries));
        through(served, LOCATIONS, &[says(PAGE)])
    };
    let reads = |served: &Served| {
        served.index.left.store(1_000, Ordering::Relaxed);
        on(served, "/about/");
        1_000 - served.index.left.load(Ordering::Relaxed)
    };
    let (none, some) = (of(""), of("{item = \"pages/team\"}, {item = \"posts/p1\"}"));
    let (first, second) = (reads(&some), reads(&some));
    let (without, again) = (reads(&none), reads(&none));
    // The two items are looked up once.
    assert_eq!((first, second), (without + 2, again));
}

#[test]
fn an_index_that_cannot_be_read_gives_no_page() {
    let served = with_menus(content(), primary("{item = \"pages/team\"}"));
    let served = through(served, LOCATIONS, &[says(PAGE)]);
    // An address of the theme's own needs nothing but its menus.
    let find = served.index.left.load(Ordering::Relaxed);
    let mut failed = None;
    for reads in 0..find.min(20) {
        served.index.left.store(reads, Ordering::Relaxed);
        match ask(&served, "/own/", now()) {
            Ok(_) => break,
            Err(error) => failed = Some(error),
        }
    }
    assert_eq!(failed, Some(AnswerError::Index(Nth::<()>::failure())));
}

#[test]
fn a_theme_without_locations_and_a_feed_get_no_menus() {
    let entries = "{item = \"pages/about\"}";
    let served = with_menus(content(), primary(entries));
    let served = through(served, "", &[says(PAGE)]);
    assert_eq!(given(&served, "/about/"), None);
    let feed = says(r#"{"template":"news.xml"}"#);
    let served = through(with_menus(content(), primary(entries)), LOCATIONS, &[feed]);
    let _ = ask(&served, "/feed/", now()).unwrap();
    // The theme's template makes no feed here, so the built-in one is used after it.
    let made = served.themes.engine.rendered();
    let made: Vec<_> = made
        .iter()
        .map(|(template, context)| (template.as_str(), context.part("menus")))
        .collect();
    assert_eq!(made, [("news.xml", None), ("feed.rss.xml", None)]);
}

#[test]
fn a_value_of_that_name_from_the_theme_goes_first() {
    let served = with_menus(content(), primary("{item = \"pages/about\"}"));
    let own = says(r#"{"template":"post","context":{"menus":"mine"}}"#);
    let served = through(served, LOCATIONS, &[own]);
    assert_eq!(given(&served, "/about/"), Some(Value::text("mine")));
}

/// What `acme/a` and `acme/b` propose for menus, a location, an end, a label with its address, and a condition.
const ADDED: [[(&str, &str, &str, &str); 4]; 2] = [
    [
        ("primary", "end", "about", ""),
        ("primary", "start", "a1", r#""kinds":["page"]"#),
        ("footer", "end", "a2", r#""path":"/about/""#),
        ("side", "end", "a3", ""),
    ],
    [
        ("primary", "end", "b1", r#""kinds":["home"]"#),
        ("primary", "end", "b2", ""),
        ("primary", "start", "b3", ""),
        ("footer", "start", "b4", r#""kinds":["not-found"]"#),
    ],
];

/// A bus whose plugins propose [`ADDED`], and `more` of `acme/b`, to the theme of `served`.
fn proposing_to(served: &Served, more: &[&str]) -> Bus {
    let theme = served.themes.active.as_ref().unwrap();
    let all = ADDED.map(|all| {
        all.map(|(location, at, label, when)| {
            format!(
                r#"{{"menu":"{location}","at":"{at}","entry":{{"label":"{label}","address":"/{label}/"}},"when":{{{when}}}}}"#
            )
        })
    });
    let [a, b] = all.each_ref().map(|all| all.each_ref().map(String::as_str));
    let sandbox = making(FakeSandbox::default(), "acme/a", &a);
    let sandbox = making(sandbox, "acme/b", &[&b, more].concat());
    let rules = Some(theme.accepts().clone());
    let judging = Proposing {
        locations: theme.templates_said().locations.clone(),
        mode: Mode::Development { dry_run: false },
        ..proposing("https://example.com/", rules).unwrap()
    };
    let events = &["request.received"][..];
    bus_of(&[("acme/a", events), ("acme/b", events)], sandbox, judging)
}

/// The value `part` of the page of `served` for `path` with what `bus` proposes, and what a developer is told.
pub fn page_with(served: &Served, bus: &Bus, path: &str, part: &str) -> (Value, String) {
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: None,
        headers: Vec::new(),
    };
    let finding = served.find(path, None, now()).unwrap();
    let (proposed, before) = bus.propose(bus.observe(None, || (asked(), None)), &NoReading);
    let make = || served.answer(finding, &before, asked, now()).unwrap();
    let facts = |_: &Answer| AnswerFacts {
        status: 200,
        headers: Vec::new(),
    };
    let (answered, answer) = bus.answer(proposed, make, facts, &NoReading);
    let Answer::Page(mut page) = answer else {
        panic!("{path}: {answer:?}");
    };
    let (_, trace) = bus.apply(answered, page.made());
    let value = rendered(served).1.part(part).cloned().unwrap();
    (value, header(&trace, "x-whisper-proposals").unwrap())
}

fn at(menus: &Value, location: &str) -> Vec<String> {
    lines(menus.part(location).unwrap().part("entries").unwrap())
}

/// FR-028, FR-034, FR-036: before and after the owner's entries, in the order of the plugins, and marked as they are.
#[test]
fn entries_of_plugins_are_around_those_of_the_owner() {
    let own = "{item = \"pages/about\"}, {label = \"G\", below = [{item = \"pages/team\"}]}";
    let served = with_menus(content(), primary(own));
    let served = through(served, LOCATIONS, &[says(PAGE)]);
    let bus = proposing_to(&served, &[]);
    let (menus, _) = page_with(&served, &bus, "/about/", "menus");
    assert_eq!(
        at(&menus, "primary"),
        [
            "a1 /a1/",
            "b3 /b3/",
            "*T /about/",
            "G none",
            "-T /about/team/",
            "*about /about/",
            "b2 /b2/",
        ]
    );
    // Entries of plugins alone do not count as a menu of the site.
    assert_eq!(at(&menus, "footer"), ["a2 /a2/"]);
    let assigned = |location: &str| menus.part(location).unwrap().part("assigned").cloned();
    assert_eq!(assigned("footer"), Some(Value::Bool(false)));
    assert_eq!(assigned("primary"), Some(Value::Bool(true)));
    let (_, request, _) = called(&served);
    let counts = r#""menus":{"footer":{"assigned":false,"entries":1},"primary":{"assigned":true,"entries":6}}"#;
    assert!(request.contains(counts), "{request}");
}

/// Research R9: what is told of an entry is what the page did with it, on every kind of page.
#[test]
fn the_page_and_what_is_told_of_it_agree() {
    let refusing = format!("{LOCATIONS}[accepts]\nmenus = false\n");
    for (manifest, more) in [
        (LOCATIONS, &[][..]),
        (LOCATIONS, &[r#"{"status":410}"#][..]),
        (refusing.as_str(), &[]),
    ] {
        let served = with_menus(content(), primary("{item = \"pages/about\"}"));
        let served = through(served, manifest, &[says(PAGE)]);
        let bus = proposing_to(&served, more);
        for path in [
            "/",
            "/about/",
            "/about/team/",
            "/nothing/",
            "/own/",
            "/2026/01/01/p1/",
        ] {
            let (menus, told) = page_with(&served, &bus, path, "menus");
            let shown = at(&menus, "primary")
                .into_iter()
                .chain(at(&menus, "footer"));
            let shown: Vec<_> = shown.collect();
            let told: Vec<_> = told
                .split(", ")
                .filter(|one| one.contains(" menu "))
                .collect();
            let all = ADDED.iter().flatten();
            assert_eq!(told.len(), all.clone().count());
            for ((location, _, label, _), told) in all.zip(told) {
                let address = format!("{label} /{label}/");
                let there = shown
                    .iter()
                    .any(|line| line.trim_start_matches('*') == address);
                assert_eq!(there, told.ends_with(" applied"), "{path} {label}: {told}");
                assert!(told.contains(&format!("menu {location} ")), "{told}");
            }
            assert!(manifest != refusing || shown.len() == 1, "{shown:?}");
        }
    }
}
