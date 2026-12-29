//! What a developer is shown of a request in development mode (specs/026-plugin-response-proposals
//! US6, contracts/http.md, *Development mode*).

use std::time::Duration;

use application::extensions::{Invocation, NoReading, RequestPhases, Spent, TraceHeaders};
use application::proposals::{Made, Mode, Proposing};
use application::themes::{Chosen, SitePage};
use domain::extension::{Ending, HostCall};
use domain::proposal::{AcceptanceRule, AcceptanceRules, Detour, Place, ProposalRefusal};
use domain::template::TemplateName;
use domain::widget::PluginWidget;
use testkit::fakes::{FakeSandbox, proposing, site_page};

use crate::proposal_events::{Bus, PAGE, answer_facts, bus_of, bus_with, facts, making, text};
use crate::support::packages::{extension, module};

const TRACED: Mode = Mode::Development { dry_run: false };
const DRY: Mode = Mode::Development { dry_run: true };
const RECEIVED: [&str; 1] = ["request.received"];

/// The page `html` of the theme's route `post`, as `bus` shows it to a visitor of `/a/`, with what was
/// proposed instead of it, and the headers of the trace.
pub fn visit(bus: &Bus, html: &str) -> (SitePage, Option<Detour>, TraceHeaders) {
    let (proposed, before) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
    let made = || SitePage {
        route: Some("GET post".to_owned()),
        ..site_page(html)
    };
    let (answered, mut page) = bus.answer(proposed, made, answer_facts, &NoReading);
    let (_, trace) = bus.apply(answered, Made::Page(&mut page));
    (page, before.detour, trace)
}

/// The header `name` of `trace`, with the times of handlers, which differ, taken out.
pub fn header(trace: &TraceHeaders, name: &str) -> Option<String> {
    let (_, value) = trace.iter().find(|(one, _)| *one == name)?;
    let words = value.split(' ').filter(|word| {
        let word = word.trim_end_matches(',');
        let time = word.strip_suffix("ms");
        time.is_none_or(|time| time.parse::<f64>().is_err())
    });
    Some(words.collect::<Vec<_>>().join(" "))
}

fn traced(plugins: &[(&str, &[&str])], sandbox: FakeSandbox, mode: Mode) -> Bus {
    let rules = AcceptanceRules::refusing([AcceptanceRule::Place(Place::BodyStart)]);
    bus_with(plugins, sandbox, Some(rules), mode)
}

#[test]
fn every_handler_and_proposal_is_told_with_what_became_of_it() {
    let elsewhere = r#"{"insert":"body-end","html":"<p>S</p>","when":{"path":"/other/"}}"#;
    let first = [
        &*text("body-end", "SECRET"),
        r#"{"header":["x-robots-tag","noindex"]}"#,
        elsewhere,
        &text("body-start", "x"),
        &text("body-end", "<blink>x</blink>"),
        &text("body-end", "<blink>y</blink>"),
        "SECRET",
    ];
    let second = [
        r#"{"header":["x-robots-tag","nofollow"]}"#,
        r#"{"status":410}"#,
        r#"{"redirect":"/elsewhere/"}"#,
        r#"{"insert":"head-end","meta":{"name":"author","content":"SECRET"}}"#,
    ];
    let sandbox = making(FakeSandbox::default(), "acme/a", &first);
    let sandbox = making(sandbox, "acme/b", &second);
    let plugins = [("acme/a", &RECEIVED[..]), ("acme/b", &RECEIVED[..])];
    let bus = traced(&plugins, sandbox, TRACED);
    let (_, _, trace) = visit(&bus, "<body></body>");
    assert_eq!(
        header(&trace, "x-whisper-route").as_deref(),
        Some("GET post")
    );
    assert_eq!(
        header(&trace, "x-whisper-handlers").as_deref(),
        Some("acme/a request.received completed acme/b request.received completed")
    );
    let proposals = header(&trace, "x-whisper-proposals").unwrap();
    assert_eq!(
        proposals.split(", ").collect::<Vec<_>>(),
        [
            "acme/a html body-end applied",
            "acme/a header x-robots-tag applied",
            "acme/a html body-end not-here",
            "acme/a html body-start discarded",
            "acme/b header x-robots-tag conflict",
            "acme/b status applied",
            "acme/b redirect conflict",
            "acme/b meta head-end no-place",
            "acme/a refused:malformed",
            "acme/a refused:markup 2x",
        ]
    );
    let all = format!("{trace:?}");
    assert!(!all.contains("SECRET") && !all.contains("noindex"), "{all}");
    assert!(
        !all.contains("elsewhere") && !all.contains("/other/"),
        "{all}"
    );
}

#[test]
fn the_time_of_a_handler_is_told_and_that_it_failed() {
    let ending = Ending::Fault {
        reason: "SECRET".to_owned(),
    };
    let sandbox = making(FakeSandbox::default(), "acme/a", &[&text("body-end", "x")]);
    let failed = Invocation {
        spent: Spent {
            clock: Duration::from_micros(5_250),
            ..Spent::default()
        },
        ..Invocation::ended(ending)
    };
    let sandbox = sandbox.running(&module("acme/a"), [failed]);
    let bus = traced(&[("acme/a", &RECEIVED)], sandbox, TRACED);
    let (page, _, trace) = visit(&bus, PAGE);
    assert_eq!(page.html, PAGE);
    let [_, (name, handlers)] = trace.as_slice() else {
        panic!("only the route and the handlers: {trace:?}");
    };
    assert_eq!(*name, "x-whisper-handlers");
    let told = "acme/a request.received failed 5.2ms";
    assert_eq!(handlers, told);
}

#[test]
fn a_dry_run_tells_the_same_and_changes_nothing() {
    let proposals = [
        &*text("body-end", "x"),
        r#"{"header":["x-robots-tag","noindex"]}"#,
        r#"{"status":410}"#,
    ];
    let shown = |mode| {
        let sandbox = making(FakeSandbox::default(), "acme/a", &proposals);
        let bus = traced(&[("acme/a", &RECEIVED)], sandbox, mode);
        let (page, detour, trace) = visit(&bus, PAGE);
        (page, detour, header(&trace, "x-whisper-proposals"))
    };
    let (page, detour, told) = shown(DRY);
    assert_eq!((page.html.as_str(), page.added.len()), (PAGE, 0));
    assert_eq!(detour, None);
    let (page, detour, applied) = shown(TRACED);
    assert_ne!(page.html, PAGE);
    assert!(detour.is_some());
    assert_eq!(told, applied);
}

#[test]
fn a_header_has_at_most_4096_bytes_and_counts_what_is_left_out() {
    // Each of these is one entry, and 64 of 16 plugins are more than fit.
    let proposals = vec![r#"{"insert":"body-end","html":"x"}"#; 16];
    let ids: Vec<_> = (10..30)
        .map(|n| format!("acme/{}{n}", "p".repeat(20)))
        .collect();
    let sandbox = ids.iter().fold(FakeSandbox::default(), |sandbox, id| {
        making(sandbox, id, &proposals)
    });
    let plugins: Vec<_> = ids.iter().map(|id| (id.as_str(), &RECEIVED[..])).collect();
    let bus = traced(&plugins, sandbox, TRACED);
    let (_, _, trace) = visit(&bus, PAGE);
    let (_, value) = trace.last().unwrap();
    assert!((3_900..=4_096).contains(&value.len()), "{}", value.len());
    let entries: Vec<_> = value.split(", ").collect();
    let (last, shown) = entries.split_last().unwrap();
    let left = 20 * 16 - shown.len();
    assert_eq!(*last, format!("+{left} more"));
    assert!(
        shown
            .iter()
            .all(|one| one.ends_with(" html body-end applied"))
    );
}

#[test]
fn only_what_the_theme_answers_is_traced() {
    let sandbox = || making(FakeSandbox::default(), "acme/a", &[r#"{"status":410}"#]);
    let trace = |mode, made: Made<'_>| {
        let bus = traced(&[("acme/a", &RECEIVED)], sandbox(), mode);
        let (proposed, _) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
        let (answered, _) = bus.answer(proposed, || site_page(PAGE), answer_facts, &NoReading);
        bus.apply(answered, made).1
    };
    let names = |trace: TraceHeaders| trace.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!(names(trace(TRACED, Made::Other)), [""; 0]);
    assert_eq!(names(trace(Mode::Serving, Made::Detour(None))), [""; 0]);
    let without = ["x-whisper-handlers", "x-whisper-proposals"];
    // A redirect that a plugin proposed has no route.
    assert_eq!(names(trace(TRACED, Made::Detour(None))), without);
    let own = trace(TRACED, Made::Detour(Some("GET /go")));
    assert_eq!(header(&own, "x-whisper-route").as_deref(), Some("GET /go"));
    let told = header(&own, "x-whisper-proposals");
    assert_eq!(told.as_deref(), Some("acme/a status conflict"));
}

#[test]
fn a_site_without_plugins_is_traced_too() {
    let bus = traced(&[], FakeSandbox::default(), TRACED);
    let (_, _, trace) = visit(&bus, PAGE);
    assert_eq!(trace, [("x-whisper-route", "GET post".to_owned())]);
    let none = traced(&[], FakeSandbox::default(), Mode::Serving);
    assert_eq!(visit(&none, PAGE).2, []);
}

/// The headers with the names that were tried for a page that `mode` traces: `tried`, and the last is used;
/// and with the theme that has it.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn templates(mode: Mode, tried: &[String]) -> [Option<String>; 2] {
    let bus = traced(&[], FakeSandbox::default(), mode);
    let names: Vec<_> = tried
        .iter()
        .map(|name| TemplateName::new(name).unwrap())
        .collect();
    let mut page = SitePage {
        chosen: Some(Box::new(Chosen {
            theme: extension("acme/child"),
            template: names.last().unwrap().clone(),
            tried: names,
        })),
        ..site_page(PAGE)
    };
    let (proposed, _) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
    let (answered, _) = bus.answer(proposed, || page.clone(), answer_facts, &NoReading);
    let (_, trace) = bus.apply(answered, Made::Page(&mut page));
    ["x-whisper-template", "x-whisper-template-theme"].map(|name| header(&trace, name))
}

/// specs/032-default-theme/contracts/http.md, *Development mode*, and FR-020.
#[test]
fn the_names_of_templates_that_were_tried_are_told_in_development_only() {
    let tried = ["category-guides/boats", "category-boats", "category"].map(str::to_owned);
    assert_eq!(
        templates(TRACED, &tried),
        [
            "category-guides/boats -, category-boats -, category used",
            "acme/child"
        ]
        .map(|told| Some(told.to_owned()))
    );
    assert_eq!(templates(Mode::Serving, &tried), [None, None]);
    let many: Vec<_> = (0..100)
        .map(|n| format!("{}-{n}", "a".repeat(80)))
        .collect();
    let [told, _] = templates(DRY, &many).map(Option::unwrap);
    assert!(told.len() <= 4_096, "{}", told.len());
    let (shown, left) = told.rsplit_once(", +").unwrap();
    let shown = shown.split(", ").count();
    assert_eq!(left, format!("{} more", many.len() - shown));
}

#[test]
fn a_call_that_was_refused_too_often_is_one_entry() {
    let many = vec![(HostCall::ResponsePropose, "{}"); 20];
    let sandbox = FakeSandbox::default().proposing(&module("acme/a"), &many);
    let bus = traced(&[("acme/a", &RECEIVED)], sandbox, TRACED);
    let (_, _, trace) = visit(&bus, PAGE);
    let told = header(&trace, "x-whisper-proposals").unwrap();
    let reason = ProposalRefusal::Malformed.as_str();
    assert_eq!(told, format!("acme/a refused:{reason} 20x"));
}

/// What a developer is told of `proposal` for a theme with `rules`, when `answer` came of the request. The owner
/// placed the widget `offers`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn told_of(
    proposal: &str,
    rules: Option<&AcceptanceRules>,
    dry_run: bool,
    answer: Made<'_>,
) -> String {
    let sandbox = making(FakeSandbox::default(), "acme/a", &[proposal]);
    let placed = PluginWidget::parse("acme/a:offers").unwrap();
    let judging = Proposing {
        mode: Mode::Development { dry_run },
        placed: [placed].into(),
        ..proposing("https://example.com/", rules.cloned()).unwrap()
    };
    let bus = bus_of(&[("acme/a", &RECEIVED[..])], sandbox, judging);
    let (proposed, _) = bus.propose(bus.observe(None, || facts("/a/")), &NoReading);
    let (answered, _) = bus.answer(proposed, || site_page(PAGE), answer_facts, &NoReading);
    let (_, trace) = bus.apply(answered, answer);
    header(&trace, "x-whisper-proposals").unwrap()
}

/// specs/034-navigation-menus FR-038, and specs/035-theme-regions-widgets FR-033.
#[test]
fn entries_and_widgets_are_told_with_their_place_and_what_became_of_them() {
    let entry = crate::proposal_events::entry("SECRET", 0);
    let widget = |name: &str| crate::proposal_events::widget(name, "SECRET");
    // The theme of these tests has no locations.
    for (proposal, rule, told, there) in [
        (entry, AcceptanceRule::Menus, "menu primary", "no-place"),
        (
            widget("offers"),
            AcceptanceRule::Widgets,
            "widget offers",
            "applied",
        ),
        (
            widget("note"),
            AcceptanceRule::Widgets,
            "widget note",
            "no-place",
        ),
    ] {
        let accepting = &AcceptanceRules::default();
        let refusing = &AcceptanceRules::refusing([rule]);
        let page = &mut site_page(PAGE);
        for dry_run in [false, true] {
            for (rules, decision) in [
                (Some(accepting), there),
                (Some(refusing), "discarded"),
                (None, "no-theme"),
            ] {
                let found = told_of(&proposal, rules, dry_run, Made::Page(page));
                assert_eq!(found, format!("acme/a {told} {decision}"));
            }
            for (rules, answer, decision) in [
                (Some(accepting), Made::Detour(None), "conflict"),
                (Some(accepting), Made::Detour(Some("GET post")), "conflict"),
                (Some(refusing), Made::Detour(None), "discarded"),
                (Some(refusing), Made::Detour(Some("GET post")), "discarded"),
                (Some(accepting), Made::Endpoint, "no-theme"),
                (None, Made::Detour(None), "no-theme"),
            ] {
                let found = told_of(&proposal, rules, dry_run, answer);
                assert_eq!(found, format!("acme/a {told} {decision}"));
            }
        }
    }
}

/// A header has each entry for which there is room, to the last byte.
#[test]
fn an_entry_that_just_fits_is_in_the_header() {
    let ending = " html body-end applied";
    // 7 plugins with 16 proposals each, whose entries all have so many bytes, and how many of those are shown.
    let shown = |bytes: usize| {
        let name = "p".repeat(bytes - ending.len() - "acme/".len() - 1);
        let ids: Vec<_> = (1..=7).map(|n| format!("acme/{name}{n}")).collect();
        let proposals = vec![r#"{"insert":"body-end","html":"x"}"#; 16];
        let sandbox = ids.iter().fold(FakeSandbox::default(), |sandbox, id| {
            making(sandbox, id, &proposals)
        });
        let plugins: Vec<_> = ids.iter().map(|id| (id.as_str(), &RECEIVED[..])).collect();
        let (_, _, trace) = visit(&traced(&plugins, sandbox, TRACED), PAGE);
        let (_, value) = trace.last().unwrap();
        value.matches(ending).count()
    };
    // Beside `, +112 more` there is room for 4,085 bytes, and between two entries there are 2.
    assert_eq!(shown(59), 67, "67 * 59 + 66 * 2 is 4,085");
    assert_eq!(shown(54), 72, "73 * 54 + 72 * 2 is 4,086");
}
