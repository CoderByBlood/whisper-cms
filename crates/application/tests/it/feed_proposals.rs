//! What plugins add to feeds, and what they answer instead (specs/031-feeds US9, FR-027 to FR-031,
//! research R12 and R13).

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]

use application::extensions::{
    EventBus, Invocation, NoReading, RequestFacts, RequestPhases, TraceHeaders,
};
use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRule, FeedRules};
use application::proposals::{InsertionMarkup, Made, Mode, PagePlaces, Proposing};
use application::serving::{Answer, Answers as _};
use application::themes::{BuiltInPages, SitePage};
use domain::configuration::BaseAddress;
use domain::content::{ContentKind, ContentPath, TypeSlug};
use domain::extension::Ending;
use domain::feed::{FeedFormat, FeedPlace, Identity};
use domain::html::PermittedHtml;
use domain::proposal::{AcceptanceRule, AcceptanceRules, Detour, ErrorStatus, Place};
use domain::template::TemplateName;
use testkit::fakes::{
    FakeExtensionStates, FakeInsertionMarkup, FakeKeptSnippets, FakeMetrics, FakeSandbox, proposing,
};
use testkit::telemetry::capture;

use crate::feed_theme::{FEED, ROUTES, feeding, of_post, rss};
use crate::proposal_events::{answer_facts, bus_of, making};
use crate::proposal_trace::header;
use crate::served::themes;
use crate::served::{SOURCES, Served};
use crate::themed::{now, post, says};

const EVENTS: [&str; 1] = ["request.received"];
const TRACED: Mode = Mode::Development { dry_run: false };

type Bus = EventBus<FakeSandbox, FakeExtensionStates, FakeMetrics, Refusing, FakeKeptSnippets>;

/// A bus whose plugins `acme/a` and `acme/b` propose `a` and `b` to a theme with `rules`.
fn bus(a: &[&str], b: &[&str], rules: Option<AcceptanceRules>, mode: Mode) -> Bus {
    let sandbox = making(FakeSandbox::default(), "acme/a", a);
    let sandbox = making(sandbox, "acme/b", b);
    let plugins = [("acme/a", &EVENTS[..]), ("acme/b", &EVENTS[..])];
    let own = proposing("https://example.com/", rules).unwrap();
    let judging = Proposing {
        rules: own.rules,
        locations: own.locations,
        placed: own.placed,
        base: own.base,
        html: own.html,
        mode,
        markup: Refusing,
        snippets: own.snippets,
    };
    bus_of(&plugins, sandbox, judging)
}

fn accepting(a: &[&str], b: &[&str]) -> Bus {
    bus(a, b, Some(AcceptanceRules::default()), TRACED)
}

/// What `served` answers at `path` with what the plugins of `bus` propose, and what a developer is told.
fn visit(served: &Served, bus: &impl RequestPhases, path: &str) -> (Answer, String) {
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: None,
        headers: Vec::new(),
    };
    let finding = served.find(path, None, now()).unwrap();
    let observed = bus.observe(finding.feed, || (asked(), None));
    let (proposed, before) = bus.propose(observed, &NoReading);
    let make = || {
        let answer = served.answer(finding, &before, asked, now());
        answer.unwrap()
    };
    let (answered, mut answer) = bus.answer(
        proposed,
        make,
        |answer| match answer {
            Answer::Page(page) => answer_facts(page),
            _ => application::extensions::AnswerFacts {
                status: 500,
                headers: Vec::new(),
            },
        },
        &NoReading,
    );
    let (_, trace): (_, TraceHeaders) = match &mut answer {
        Answer::Page(page) => bus.apply(answered, page.made()),
        Answer::Detour { .. } | Answer::NoFeed { .. } => bus.apply(answered, Made::Detour(None)),
        _ => bus.apply(answered, Made::Other),
    };
    let told = header(&trace, "x-whisper-proposals").unwrap_or_default();
    (answer, told)
}

fn page(served: &Served, bus: &impl RequestPhases, path: &str) -> (SitePage, String) {
    match visit(served, bus, path) {
        (Answer::Page(page), told) => (page, told),
        other => panic!("{path}: {other:?}"),
    }
}

/// The site whose theme makes a correct feed of the two posts of a term.
fn site() -> Served {
    let (a, b) = (of_post("a"), of_post("b"));
    feeding(&ROUTES, &rss(&[&b, &a]), &[], vec![says(FEED)])
}

fn category(text: &str, when: &str) -> String {
    format!(r#"{{"insert":"entry","element":"category","text":"{text}","when":{{{when}}}}}"#)
}

#[test]
fn a_theme_s_feed_gets_what_plugins_add_in_their_order() {
    let served = site();
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let later = r#"{"insert":"feed","element":"ttl","text":"6"}"#;
    let vary = r#"{"header":["vary","accept"]}"#;
    let bus = accepting(
        &[&category("a", ""), ttl, vary],
        &[&category("b", ""), later],
    );
    let (page, told) = page(&served, &bus, "/category/news/feed/");
    let added = "<category>a</category><category>b</category></item>";
    assert_eq!(page.html.matches(added).count(), 2, "{}", page.html);
    assert_eq!(page.html.matches("<ttl>5</ttl><item>").count(), 1);
    assert!(!page.html.contains("<ttl>6"));
    assert!(page.sent_headers().any(|one| one == ("vary", "accept")));
    assert_eq!(
        told,
        "acme/a element entry applied, acme/a element feed applied, acme/a header vary applied, \
         acme/b element entry applied, acme/b element feed conflict"
    );
    // Without the plugins, it is there without all that.
    let none = accepting(&[], &[]);
    let (page, told) = self::page(&served, &none, "/category/news/feed/");
    let (a, b) = (of_post("a"), of_post("b"));
    assert_eq!((page.html, told), (rss(&[&b, &a]), String::new()));
}

#[test]
fn conditions_of_entries_are_about_their_pages() {
    let served = site();
    let only = [
        category("path", r#""path":"/2026/01/02/""#),
        category("post", r#""kinds":["post"]"#),
        category("page", r#""kinds":["page"]"#),
        category("term", r#""kinds":["archive:categories"]"#),
        category("rss", r#""format":"rss""#),
        category("atom", r#""format":"atom""#),
    ];
    let only: Vec<&str> = only.iter().map(String::as_str).collect();
    let feed = |text: &str, when: &str| {
        format!(r#"{{"insert":"feed","element":"category","text":"{text}","when":{{{when}}}}}"#)
    };
    let of_feed = [
        feed("home", r#""kinds":["home"]"#),
        feed(
            "list",
            r#""kinds":["archive:categories"],"path":"/category/news/""#,
        ),
    ];
    let of_feed: Vec<&str> = of_feed.iter().map(String::as_str).collect();
    let (page, told) = page(&served, &accepting(&only, &of_feed), "/category/news/feed/");
    for (text, count) in [
        ("path", 1),
        ("post", 2),
        ("page", 0),
        ("term", 0),
        ("rss", 2),
        ("atom", 0),
        ("home", 0),
        ("list", 1),
    ] {
        let found = page.html.matches(&format!(">{text}<")).count();
        assert_eq!(found, count, "{text}: {}", page.html);
    }
    assert_eq!(told.matches("applied").count(), 4, "{told}");
    assert_eq!(told.matches("not-here").count(), 4, "{told}");
}

/// An entry of a type that the site declares.
#[test]
fn a_condition_can_name_a_type_of_the_site() {
    let own = domain::content::ContentId::new(
        ContentKind::Custom(TypeSlug::new("recipes").unwrap()),
        ContentPath::new("soup").unwrap(),
    );
    let soup = Identity::of_item(&BaseAddress::parse("https://example.com/").unwrap(), &own);
    let mut served = feeding(&ROUTES, &rss(&[soup.as_str()]), &[], vec![says(FEED)]);
    let text = post("Soup", 5, "", "x\n");
    served.index = crate::themed::site(&[("content/recipes/soup.md", &text)]).index;
    let only = [
        category("item", r#""kinds":["item:recipes"]"#),
        category("other", r#""kinds":["item:docs"]"#),
    ];
    let bus = accepting(&[&only[0], &only[1]], &[]);
    let (page, told) = page(&served, &bus, "/recipes/feed/");
    assert!(
        page.html.contains("<category>item</category></item>"),
        "{}",
        page.html
    );
    assert_eq!(
        told,
        "acme/a element entry applied, acme/a element entry not-here"
    );
}

/// A feed at an address of the theme's own belongs to no page of the site: its path is its own.
#[test]
fn a_feed_of_the_theme_s_own_gets_them_too() {
    let served = feeding(&ROUTES, &rss(&[]), &[], vec![says(FEED)]);
    let here = r#"{"insert":"feed","element":"ttl","text":"5","when":{"path":"/podcast/"}}"#;
    let post = r#"{"insert":"feed","element":"copyright","text":"a","when":{"kinds":["post"]}}"#;
    let (page, told) = page(&served, &accepting(&[here, post], &[]), "/podcast/");
    assert!(page.html.contains("<ttl>5</ttl>"), "{}", page.html);
    assert_eq!(
        told,
        "acme/a element feed applied, acme/a element feed not-here"
    );
}

#[test]
fn texts_get_html_that_is_checked_again_with_them() {
    let (a, summary) = (of_post("a"), "&lt;p&gt;Hi&lt;/p&gt;");
    let xml = rss(&[&a]).replace(
        "</item>",
        &format!("<description>{summary}</description></item>"),
    );
    let served = feeding(&ROUTES, &xml, &[], vec![says(FEED)]);
    let start = r##"{"insert":"entry-text-start","html":"<p><a href=\"#n\">n</a></p>"}"##;
    let end = r#"{"insert":"entry-text-end","html":"<p>e</p>"}"#;
    let (page, told) = page(&served, &accepting(&[start, end], &[]), "/feed/");
    let whole = format!(
        "&lt;p&gt;&lt;a href=&quot;https://example.com/2026/01/02/a/#n&quot;&gt;n&lt;/a&gt;&lt;/p&gt;\
         {summary}&lt;p&gt;e&lt;/p&gt;"
    );
    assert!(page.html.contains(&whole), "{}", page.html);
    assert_eq!(told.matches("applied").count(), 2, "{told}");
}

#[test]
fn nothing_for_pages_is_for_feeds_and_the_reverse() {
    let served = site();
    let html = r#"{"insert":"body-end","html":"a"}"#;
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    // Whatever the theme accepts.
    for rules in [
        AcceptanceRules::default(),
        AcceptanceRules::refusing([AcceptanceRule::Place(Place::BodyEnd)])
            .with_feeds([(AcceptanceRule::Place(Place::Feed(FeedPlace::Feed)), false)]),
    ] {
        let of_page = bus(&[html], &[], Some(rules.clone()), TRACED);
        let (feed, told) = page(&served, &of_page, "/feed/");
        assert_eq!(told, "acme/a html body-end not-here");
        assert!(!feed.html.contains("</item>a"));
        let of_feed = bus(&[ttl], &[], Some(rules), TRACED);
        let own = ["GET fallback", "GET post"];
        let served = feeding(&own, "", &[], vec![says(r#"{"template":"post"}"#)]);
        let (page, told) = page(&served, &of_feed, "/2026/01/02/a/");
        assert_eq!(told, "acme/a element feed not-here");
        assert!(!page.html.contains("ttl"));
    }
}

#[test]
fn a_theme_says_what_it_accepts_for_feeds() {
    let served = site();
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let gone = r#"{"status":410}"#;
    let refuse = |rule| AcceptanceRules::default().with_feeds([(rule, false)]);
    let place = |place| AcceptanceRule::Place(Place::Feed(place));
    let strict = bus(
        &[ttl, &category("a", "")],
        &[],
        Some(refuse(place(FeedPlace::Feed))),
        TRACED,
    );
    let (feed, told) = page(&served, &strict, "/feed/");
    assert!(feed.html.contains("<category>") && !feed.html.contains("<ttl>"));
    assert!(told.starts_with("acme/a element feed discarded"), "{told}");
    let strict = bus(&[gone], &[], Some(refuse(AcceptanceRule::Status)), TRACED);
    let (_, told) = page(&served, &strict, "/feed/");
    assert_eq!(told, "acme/a status discarded");
    // For pages it accepts that.
    let answer = visit(&served, &strict, "/2026/01/02/a/").1;
    assert_eq!(answer, "", "a built-in page, which shows nothing");
}

/// The first is the answer, and the theme is not asked.
#[test]
fn a_status_and_a_redirect_take_the_place_of_a_feed() {
    let served = site();
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let gone = accepting(&[r#"{"status":410}"#, ttl], &[]);
    for path in ["/feed/", "/podcast/", "/feed/atom/"] {
        let status = ErrorStatus::new(410).unwrap();
        let (answer, told) = visit(&served, &gone, path);
        assert_eq!(answer, Answer::NoFeed { status }, "{path}");
        assert!(told.starts_with("acme/a status applied"), "{told}");
    }
    let moved = accepting(&[r#"{"redirect":"/new/feed/"}"#], &[]);
    let (answer, _) = visit(&served, &moved, "/feed/");
    assert!(
        matches!(&answer, Answer::Detour { location, .. } if location == "/new/feed/"),
        "{answer:?}"
    );
    assert_eq!(served.themes.sandbox.calls(), []);
    // It is ignored where there is no feed.
    let nothing = served.find("/2026/01/02/a/feed/", None, now()).unwrap();
    assert_eq!(nothing.feed, None);
}

/// The site whose built-in feeds are correct, of a theme with `routes` that always ends as `ending`.
fn built_in(routes: &[&str], ending: Ending) -> Served {
    let runs = vec![Invocation::ended(ending)];
    let mut served = feeding(routes, &rss(&[]), &[], runs);
    let name = TemplateName::new("feed.rss.xml").unwrap();
    let entry = rss(&[&of_post("a")]);
    themes(&mut served).engine = served.themes.engine.clone().rendering(&name, &entry);
    themes(&mut served).built_in = BuiltInPages::compile(&served.themes.engine, &SOURCES);
    served
}

#[test]
fn the_built_in_feed_gets_them_only_where_the_theme_works_and_has_no_route() {
    let only = [category("a", "")];
    let only: Vec<&str> = only.iter().map(String::as_str).collect();
    let fault = || Ending::Fault {
        reason: "broken".to_owned(),
    };
    let added = |served: &Served| {
        let (page, told) = page(served, &accepting(&only, &[]), "/feed/");
        assert_eq!((page.status, page.route), (200, None));
        let added = page.html.contains("<category>");
        assert_eq!(told.contains(" applied"), added, "{told}");
        added
    };
    let pages = built_in(&["GET fallback"], fault());
    assert!(added(&pages));
    // Its pages fail, until it is in quarantine.
    for _ in 0..5 {
        visit(&pages, &accepting(&[], &[]), "/2026/01/02/a/");
    }
    assert!(!added(&pages));
    assert_eq!(pages.themes.sandbox.calls().len(), 5);
    // Its feeds fail.
    assert!(!added(&built_in(&ROUTES, fault())));
    let mut none = built_in(&ROUTES, fault());
    themes(&mut none).active = None;
    assert!(!added(&none));
}

#[test]
fn in_a_dry_run_they_are_only_told() {
    let served = site();
    let mode = Mode::Development { dry_run: true };
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let bus = bus(&[ttl], &[], Some(AcceptanceRules::default()), mode);
    let (page, told) = page(&served, &bus, "/feed/");
    assert_eq!(told, "acme/a element feed applied");
    assert!(!page.html.contains("ttl"), "{}", page.html);
}

/// A theme that is not active accepts nothing.
#[test]
fn without_rules_nothing_is_decided() {
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let (page, told) = page(&site(), &bus(&[ttl], &[], None, TRACED), "/feed/");
    assert_eq!(told, "acme/a element feed no-theme");
    assert!(!page.html.contains("ttl"));
}

/// Markup that finds a feed wrong in which something refers to `wrong`.
struct Refusing;

impl FeedMarkup for Refusing {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        if text.contains("wrong") {
            return Err(FeedFault {
                rule: FeedRule::Xml,
                line: 1,
                column: 1,
            });
        }
        FakeInsertionMarkup.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeInsertionMarkup.feed_places(feed, format)
    }
}

impl InsertionMarkup for Refusing {
    fn snippet(&self, html: &str, _: &PermittedHtml) -> Option<String> {
        Some(html.to_owned())
    }

    fn places(&self, page: &str) -> PagePlaces {
        FakeInsertionMarkup.places(page)
    }
}

/// A last defense: no reader gets a feed that plugins broke.
#[test]
fn a_feed_that_would_be_wrong_gets_nothing() {
    let ttl = r#"{"insert":"feed","element":"ttl","text":"5"}"#;
    let wrong = r#"{"insert":"feed","element":"category","text":"wrong"}"#;
    let vary = r#"{"header":["vary","a"]}"#;
    let bus = accepting(&[ttl, wrong, vary], &[]);
    let ((page, told), captured) = capture(|_| page(&site(), &bus, "/feed/"));
    assert!(!page.html.contains("ttl"), "{}", page.html);
    let logged = format!("{captured:?}");
    assert!(
        logged.contains("a feed gets nothing from plugins"),
        "{logged}"
    );
    assert_eq!(
        told,
        "acme/a element feed no-place, acme/a element feed no-place, acme/a header vary applied"
    );
}

fn detour(bus: &Bus, feed: Option<FeedFormat>) -> Option<Detour> {
    let request = RequestFacts {
        method: "GET".to_owned(),
        path: "/feed/".to_owned(),
        query: None,
        headers: Vec::new(),
    };
    bus.propose(bus.observe(feed, || (request, None)), &NoReading)
        .1
        .detour
}

#[test]
fn a_detour_is_judged_by_what_the_request_is_for() {
    let rules = AcceptanceRules::refusing([AcceptanceRule::Status])
        .with_feeds([(AcceptanceRule::Status, true)]);
    let bus = bus(&[r#"{"status":410}"#], &[], Some(rules), Mode::Serving);
    assert!(detour(&bus, Some(FeedFormat::Atom)).is_some());
    assert_eq!(detour(&bus, None), None);
}

/// specs/034-navigation-menus: a feed has no menus.
#[test]
fn an_entry_of_a_menu_is_not_for_a_feed() {
    let entry = crate::proposal_events::entry("a", 0);
    for path in ["/category/news/feed/", "/feed/"] {
        let (_, told) = page(&site(), &accepting(&[&entry], &[]), path);
        assert_eq!(told, "acme/a menu primary not-here", "{path}");
    }
}

/// specs/035-theme-regions-widgets: nor has it regions.
#[test]
fn a_widget_is_not_for_a_feed() {
    let widget = crate::proposal_events::widget("offers", "a");
    for path in ["/category/news/feed/", "/feed/"] {
        let (_, told) = page(&site(), &accepting(&[&widget], &[]), path);
        assert_eq!(told, "acme/a widget offers not-here", "{path}");
    }
}
