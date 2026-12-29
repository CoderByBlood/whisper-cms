//! What plugins read of published content while they handle a request
//! (specs/038-sitemaps-discovery FR-032 to FR-035, research R6, R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::sync::atomic::Ordering;

use application::configuration::ProblemCode;
use application::content::Asked;
use application::discovery::SitemapContent as _;
use application::extensions::{
    Call, During, LookupRefusal, NoReading, Reading, RequestPhases as _,
};
use application::proposals::{Made, Mode};
use application::serving::{AnswerError, Answers as _, ReadApart};
use domain::address::Address;
use domain::content::{ContentChange, ContentId, ContentKind};
use domain::extension::{Capability, HostCall, InvocationLimits, Need, Phase};
use domain::proposal::AcceptanceRules;
use domain::theme::LookupLimits;
use testkit::fakes::{FakeRenderedItems, FakeSandbox, served_commit, site_page};
use testkit::packages::Package;

use crate::history::published;
use crate::nth::Nth;
use crate::proposal_events::{Bus, PAGE, answer_facts, bus_with, facts, making, text};
use crate::served::{Served, ask, id};
use crate::support::packages::{Shop, module, problems, signed};
use crate::themed::{asking, now, post, site};

/// What each of `lookups` gives a plugin in one call on `served`, whose page shows `shown`, if the call may
/// know it.
fn replies(
    served: &Served,
    shown: Option<(&ContentId, bool)>,
    lookups: &[&str],
) -> (Vec<Result<String, LookupRefusal>>, Asked) {
    let reading = served.reading(shown.map(|(id, _)| id.clone()), now());
    let may = shown.is_none_or(|(_, may)| may);
    let mut asked = Asked::default();
    let replies = lookups
        .iter()
        .map(|lookup| reading.look_up(lookup.as_bytes(), may, &mut asked))
        .collect();
    (replies, asked)
}

/// What `lookup` gives a plugin on `served`.
fn reply(served: &Served, lookup: &str) -> String {
    replies(served, None, &[lookup]).0.remove(0).unwrap()
}

fn boats() -> Served {
    let red = post(
        "Red",
        2,
        "tags = [\"sea\"]",
        "# Red *boat*\n\nIt sails & sails.\n",
    );
    let hidden = post("Hidden", 3, "", "Secret\n").replace("published", "draft");
    site(&[
        ("content/posts/red.md", &red),
        ("content/posts/hidden.md", &hidden),
        ("content/pages/about.md", &published("", "Us\n")),
    ])
}

#[test]
fn a_plugin_finds_what_visitors_find() {
    let served = boats();
    let item = reply(&served, r#"{"item":"/2026/01/02/red/"}"#);
    assert!(item.contains(r#""title":"Red""#), "{item}");
    // Nothing of the content is there unless it is asked for.
    assert!(
        !item.contains("sails") || item.contains("excerpt"),
        "{item}"
    );
    assert!(!item.contains(r#""text""#), "{item}");
    let posts = reply(&served, r#"{"items":"post"}"#);
    assert!(posts.contains(r#""total":1"#), "{posts}");
    for none in [
        r#"{"item":"/2026/01/03/hidden/"}"#,
        r#"{"item":"/no/"}"#,
        r#"{"items":"boats"}"#,
        r#"{"items":"post","term":"tags:no"}"#,
        // Menus are shown at the locations of a theme.
        r#"{"menu":"primary"}"#,
        r#"{"shown":{}}"#,
        // Only a filter has entries.
        r#"{"shown":{"entry":0}}"#,
    ] {
        assert_eq!(reply(&served, none), "null", "{none}");
    }
    let listings = reply(&served, r#"{"listings":true}"#);
    assert!(listings.starts_with('['), "{listings}");
}

#[test]
fn a_plugin_gets_the_text_and_never_the_html() {
    let served = boats();
    for lookup in [
        r#"{"item":"/2026/01/02/red/","text":true}"#,
        r#"{"items":"post","text":true}"#,
    ] {
        let given = reply(&served, lookup);
        assert!(
            given.contains(r#""text":"Red *boat* It sails & sails.","text_cut":false"#),
            "{given}"
        );
        assert!(!given.contains(r#""body""#), "{given}");
    }
    for lookup in [
        r#"{"item":"/2026/01/02/red/","body":true}"#,
        r#"{"items":"post","bodies":true}"#,
        r#"{"shown":{},"body":true}"#,
        "no lookup",
    ] {
        let (replies, asked) = replies(&served, None, &[lookup]);
        assert!(
            matches!(replies[..], [Err(LookupRefusal::Bad(_))]),
            "{lookup}"
        );
        assert_eq!(asked.lookups(), 0);
    }
}

#[test]
fn what_the_page_shows_is_known_only_to_who_may_know_it() {
    let served = boats();
    let shown = r#"{"shown":{},"text":true}"#;
    let by_address = reply(&served, r#"{"item":"/2026/01/02/red/","text":true}"#);
    let on = |id: &ContentId, may| {
        let (mut replies, _) = replies(&served, Some((id, may)), &[shown]);
        replies.remove(0).unwrap()
    };
    let red = served
        .find("/2026/01/02/red/", None, now())
        .unwrap()
        .shown()
        .cloned()
        .unwrap();
    assert_eq!(on(&red, true), by_address);
    assert_eq!(on(&red, false), "null");
    // An item that is hidden meanwhile is as if there were none.
    let hidden = id(ContentKind::Post, "hidden");
    assert_eq!(on(&hidden, true), "null");
    // A listing shows no item.
    assert_eq!(served.find("/", None, now()).unwrap().shown(), None);
}

#[test]
fn a_long_text_is_cut_and_says_so() {
    let long = post("Long", 2, "", &"word ".repeat(20_000));
    let served = site(&[("content/posts/long.md", &long)]);
    let given = reply(&served, r#"{"item":"/2026/01/02/long/","text":true}"#);
    assert!(given.contains(r#""text_cut":true"#));
    assert!(
        (64 << 10..66 << 10).contains(&given.len()),
        "{}",
        given.len()
    );
}

/// FR-035: 20 lookups, and 8 MiB of texts together.
/// The build writes the host interface that a plugin which reads needs; an old one by hand is refused.
#[test]
fn a_plugin_that_reads_needs_a_host_that_lets_it() {
    let told = |package: Package, host: &str| {
        let asking = package.requesting(Capability::ReadContent, Need::Required);
        let package = asking.manifest_with("\"^0.3\"", host);
        let checked = Shop::with(&signed(package)).check(None, None);
        let refused =
            checked.map_or_else(|refused| problems(Err::<(), _>(refused)), |_| Vec::new());
        let told = refused.into_iter();
        told.map(|one| (one.code, one.message, one.help))
            .collect::<Vec<_>>()
    };
    let plugin = || Package::plugin("acme/seo", "1.0.0");
    assert_eq!(told(plugin(), "\"^0.3.15\""), []);
    let old = told(plugin(), "\"^0.3.14\"");
    let [(ProblemCode::IncompatibleHost, message, Some(help))] = &old[..] else {
        panic!("{old:?}");
    };
    let why = "reads published content, which plugins can since host interface 0.3.15";
    assert!(message.contains(why), "{message}");
    assert_eq!(help, "write `host_interface = \"^0.3.15\"`");
    // So does whoever guides crawlers, themes too.
    for (package, what) in [
        (plugin(), "plugin"),
        (Package::theme("acme/plain", "1.0.0"), "theme"),
    ] {
        let package = package.requesting(Capability::GuideCrawlers, Need::Optional);
        let old = told(package.clone(), "\"^0.3.14\"");
        let why = format!("the {what} guides crawlers, which came with host interface 0.3.15");
        assert!(old[0].1.contains(&why), "{old:?}");
        assert_eq!(told(package, "\"^0.3.15\""), []);
    }
    // Whoever hears of changes, whatever else it does.
    let follows = plugin().requesting(Capability::FollowContent, Need::Optional);
    let old = told(follows.clone(), "\"^0.3.15\"");
    let why = "the plugin follows changes of content, which came with host interface 0.3.16";
    assert!(old[0].1.contains(why), "{old:?}");
    assert_eq!(told(follows, "\"^0.3.16\""), []);
    // Themes could do so before.
    assert_eq!(
        told(Package::theme("acme/plain", "1.0.0"), "\"^0.3.14\""),
        []
    );
}

#[test]
fn a_call_has_no_more_than_it_may() {
    let served = boats();
    let (found, asked) = replies(&served, None, &[r#"{"item":"/no/"}"#; 21]);
    assert_eq!(found[20], Err(LookupRefusal::Enough));
    assert!(found[..20].iter().all(Result::is_ok));
    assert_eq!(asked.lookups(), 20);

    let long = post("Long", 2, "", &"word ".repeat(20_000));
    let names: Vec<_> = (0..20).map(|n| format!("content/posts/l{n}.md")).collect();
    let files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), long.as_str()))
        .collect();
    let mut served = site(&files);
    served.rendered = FakeRenderedItems::new(1 << 30);
    let page = r#"{"items":"post","per_page":20,"text":true}"#;
    let (found, _) = replies(&served, None, &[page; 9]);
    let good = found.iter().take_while(|reply| reply.is_ok()).count();
    // Each has 20 texts of 64 KiB.
    assert_eq!(good, 7);
    assert_eq!(
        found[7..],
        [Err(LookupRefusal::Enough), Err(LookupRefusal::Enough)]
    );
}

/// Whatever read fails, the answer is that there is nothing, and why is known.
#[test]
fn a_site_that_cannot_be_read_gives_nothing_and_says_why() {
    for lookup in [
        r#"{"item":"/2026/01/02/red/","text":true}"#,
        r#"{"items":"post","term":"tags:sea"}"#,
        r#"{"listings":true}"#,
    ] {
        let served = boats();
        let good = (0..1_000).find(|left| {
            served.index.left.store(*left, Ordering::Relaxed);
            let (replies, asked) = replies(&served, None, &[lookup]);
            if let Some(error) = asked.failed() {
                assert!(matches!(error, AnswerError::Index(_)), "{error:?}");
                assert_eq!(replies, [Ok("null".to_owned())]);
            }
            asked.failed().is_none()
        });
        assert!(good.unwrap() > 0, "{lookup}");
    }
}

/// Answers every lookup alike, and keeps what it was asked.
#[derive(Default)]
struct Noted {
    /// Each lookup, whether the call may know what is shown, and how many the call asked before.
    asked: RefCell<Vec<(String, bool, usize)>>,
    fails: bool,
}

impl Reading for Noted {
    fn look_up(
        &self,
        lookup: &[u8],
        shown: bool,
        asked: &mut Asked,
    ) -> Result<String, LookupRefusal> {
        let lookup = String::from_utf8(lookup.to_vec()).unwrap();
        let note = (lookup, shown, asked.lookups());
        self.asked.borrow_mut().push(note);
        asked.answered(1);
        if self.fails {
            asked.fail(Nth::<()>::failure().into());
        }
        Ok("7".to_owned())
    }
}

const EVENTS: [&str; 3] = ["request.received", "content.resolved", "response.answering"];

fn bus(sandbox: FakeSandbox) -> Bus {
    let rules = Some(AcceptanceRules::default());
    bus_with(&[("acme/a", &EVENTS)], sandbox, rules, Mode::Serving)
}

/// The page that a visitor gets of `bus`, whose plugins read `reading`.
fn visit(bus: &Bus, reading: &Noted) -> String {
    let (proposed, _) = bus.propose(bus.observe(None, || facts("/a/")), reading);
    let (answered, mut page) = bus.answer(proposed, || site_page(PAGE), answer_facts, reading);
    let (_, trace) = bus.apply(answered, Made::Page(&mut page));
    assert_eq!(trace, []);
    page.html
}

#[test]
fn every_handler_of_a_request_reads_and_counts_for_itself() {
    let lookups = [r#"{"shown":{}}"#, r#"{"item":"/a/"}"#];
    let bus = bus(FakeSandbox::default().asking(&module("acme/a"), &lookups));
    let noted = Noted::default();
    visit(&bus, &noted);
    let asked = noted.asked.into_inner();
    // What is shown is known once the content is found.
    let expected = [false, true, true].map(|shown| {
        let [first, second] = lookups.map(str::to_owned);
        [(first, shown, 0), (second, shown, 1)]
    });
    assert_eq!(asked, expected.concat());
    assert_eq!(bus.sandbox().replies(), vec![Ok("7".to_owned()); 6]);
}

/// specs/039-live-content-updates FR-027: what happens outside a request is told to plugins that can read what is
/// published. No page shows anything then.
#[test]
fn the_handlers_of_the_system_read_too() {
    let lookup = r#"{"item":"/a/"}"#;
    let sandbox = FakeSandbox::default().asking(&module("acme/a"), &[lookup]);
    let events = ["system.started", "system.stopping", "content.changed"];
    let rules = Some(AcceptanceRules::default());
    let bus = bus_with(&[("acme/a", &events)], sandbox, rules, Mode::Serving);
    let noted = Noted::default();
    bus.started(&served_commit(), &noted);
    let published = ContentChange::published(ContentKind::Page, Address::home());
    assert_eq!(bus.changed(&[published], &noted), 1);
    bus.closing(&served_commit(), &noted);
    let asked = noted.asked.into_inner();
    assert_eq!(asked, vec![(lookup.to_owned(), false, 0); 3]);
}

#[test]
fn nothing_is_read_for_a_plugin_that_does_not_ask() {
    let bus = bus(FakeSandbox::default());
    let noted = Noted::default();
    visit(&bus, &noted);
    assert_eq!(bus.sandbox().calls().len(), 3);
    assert_eq!(noted.asked.into_inner(), []);
}

/// What a plugin makes of a site that could not be read is left out, and it is asked again the next time,
/// however often that happens.
#[test]
fn a_site_that_cannot_be_read_is_not_the_plugin_s_fault() {
    let says = text("body-end", "a");
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&says]);
    let bus = bus(sandbox.asking(&module("acme/a"), &[r#"{"item":"/a/"}"#]));
    let broken = Noted {
        fails: true,
        ..Noted::default()
    };
    for _ in 0..10 {
        assert_eq!(visit(&bus, &broken), PAGE);
    }
    assert_eq!(bus.sandbox().calls().len(), 30);
    let page = visit(&bus, &Noted::default());
    assert_eq!(page, "<head></head><body>aaa</body>");
}

#[test]
fn a_handler_of_no_page_reads_nothing_and_an_endpoint_reads() {
    let mut asked = Asked::default();
    let nothing = NoReading.look_up(br#"{"item":"/a/"}"#, true, &mut asked);
    assert_eq!(nothing, Err(LookupRefusal::Enough));

    let endpoint = testkit::conformance::answering::asked().endpoint.unwrap();
    let call = Call::endpoint(endpoint, &InvocationLimits::STANDARD);
    assert!(call.allows(HostCall::ContentFind) && call.allows(HostCall::ContentRead));
    assert!(!call.allows(HostCall::ResponsePropose));

    // So does what handles an event that was sent there.
    let call = testkit::conformance::emitting::told(During::Endpoint);
    assert!(call.allows(HostCall::ContentFind) && call.allows(HostCall::ContentRead));
    assert!(!call.allows(HostCall::ResponsePropose));
}

/// The bytes of all answers may be as many as the limit, and one more is too many.
#[test]
fn a_call_that_has_exactly_the_most_may_ask_again() {
    let mut asked = Asked::default();
    asked.answered(LookupLimits::BODY_BYTES);
    assert!(!asked.enough());
    asked.answered(1);
    assert!(asked.enough());
}

/// Who asked is told with each lookup that is counted.
#[test]
fn lookups_are_counted_by_who_asks() {
    let askers = |served: &Served| {
        let recorded = served.metrics.recorded().into_iter();
        let of_lookups = recorded.filter(|one| one.name == "whisper.extension.lookups");
        let labels = of_lookups.flat_map(|one| one.labels);
        labels
            .filter(|(key, _)| *key == "asker")
            .map(|(_, asker)| asker)
            .collect::<Vec<_>>()
    };
    let lookup = r#"{"item":"/no/"}"#;
    let served = boats();
    let _found = reply(&served, lookup);
    let entries = ReadApart {
        served: &served,
        index: &served.index,
    };
    let filter = entries.reading_of(&[None], now());
    let mut asked = Asked::during(Phase::Sitemap);
    assert!(filter.look_up(lookup.as_bytes(), true, &mut asked).is_ok());
    assert_eq!(askers(&served), ["plugin", "sitemap"]);
    let served = asking(boats(), &[lookup]);
    assert!(ask(&served, "/no/", now()).is_ok());
    assert_eq!(askers(&served), ["theme"]);
}
