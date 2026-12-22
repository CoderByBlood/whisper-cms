//! Plugins that propose something when they are told of an event of another
//! (specs/081-plugin-events US6, research R8).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::extensions::Invocation;
use application::proposals::{Mode, Proposing};
use domain::extension::Ending;
use domain::proposal::{AcceptanceRules, Detour, ProposalRefusal};
use testkit::fakes::{FakeSandbox, proposing};

use crate::proposal_events::{Bus, PAGE, making, text, visit};
use crate::proposal_trace::{header, visit as traced};
use crate::support::packages::module;
use crate::support::telling::{Plugin, counter, emitting, judging_bus, shop, viewed};

const GONE: &str = r#"{"status":410}"#;

/// A bus for `plugins` and a theme that accepts everything.
fn bus(plugins: &[Plugin<'_>], sandbox: FakeSandbox, mode: Mode) -> Bus {
    let judging = proposing("https://example.com/", Some(AcceptanceRules::default()));
    let judging = Proposing {
        mode,
        ..judging.unwrap()
    };
    judging_bus(plugins, sandbox, judging)
}

/// The shop, which emits one event when it handles each of `events`.
fn emitter() -> FakeSandbox {
    emitting(&[("acme/shop", &[&viewed(1)])])
}

/// Scenario 1.
#[test]
fn what_a_subscriber_proposes_is_applied() {
    for event in ["request.received", "content.resolved", "response.answering"] {
        let events = [event];
        let plugins = [shop("acme/shop", &events), counter("acme/tips")];
        let sandbox = making(emitter(), "acme/tips", &[&text("body-end", "new")]);
        let bus = bus(&plugins, sandbox, Mode::Serving);
        let (page, detour) = visit(&bus, "/a/");
        assert_eq!(page.html, "<head></head><body>new</body>", "{event}");
        assert_eq!(detour, None);
    }
}

/// Scenario 2: a status is in time until the page is made.
#[test]
fn a_status_is_too_late_when_the_page_was_made() {
    for (event, answer) in [
        ("request.received", Ok(())),
        ("content.resolved", Ok(())),
        ("response.answering", Err(ProposalRefusal::TooLate)),
    ] {
        let events = [event];
        let plugins = [shop("acme/shop", &events), counter("acme/tips")];
        let sandbox = making(emitter(), "acme/tips", &[GONE]);
        let bus = bus(&plugins, sandbox, Mode::Serving);
        let (_, detour) = visit(&bus, "/a/");
        let proposed = matches!(detour, Some(Detour::Status(_)));
        assert_eq!(proposed, answer.is_ok(), "{event}: {detour:?}");
        assert_eq!(bus.sandbox().answers(), [answer]);
    }
}

/// Scenario 4: `acme/first` is told only of the later event, and still wins.
#[test]
fn the_order_of_the_plugins_decides_and_not_that_of_the_events() {
    let robots = |value: &str| format!(r#"{{"header":["x-robots-tag","{value}"]}}"#);
    let (first, own) = (robots("noindex"), robots("nofollow"));
    let sandbox = making(emitter(), "acme/shop", &[&own]);
    let sandbox = making(sandbox, "acme/first", &[&first]);
    let plugins = [
        shop("acme/shop", &["request.received"]),
        counter("acme/first"),
    ];
    let mode = Mode::Development { dry_run: false };
    let (_, _, trace) = traced(&bus(&plugins, sandbox, mode), PAGE);
    assert_eq!(
        header(&trace, "x-whisper-proposals").as_deref(),
        Some("acme/first header x-robots-tag applied, acme/shop header x-robots-tag conflict")
    );
    // And a developer sees by which event a plugin was told.
    assert_eq!(
        header(&trace, "x-whisper-handlers").as_deref(),
        Some("acme/shop request.received completed acme/first acme/shop:viewed completed")
    );
}

/// Scenario 5.
#[test]
fn a_subscriber_that_uses_its_part_up_proposed_nothing() {
    for ending in [Ending::OutOfWork, Ending::OutOfTime] {
        let sandbox = making(emitter(), "acme/tips", &[&text("body-end", "new")]);
        let sandbox = sandbox.running(&module("acme/tips"), [Invocation::ended(ending)]);
        let plugins = [
            shop("acme/shop", &["request.received"]),
            counter("acme/tips"),
        ];
        let bus = bus(&plugins, sandbox, Mode::Development { dry_run: false });
        let (page, _, trace) = traced(&bus, PAGE);
        assert_eq!(page.html, PAGE);
        let handlers = header(&trace, "x-whisper-handlers").unwrap();
        assert!(
            handlers.ends_with("acme/tips acme/shop:viewed used-up"),
            "{handlers}"
        );
    }
}

/// Each time that a plugin is told is a handler with limits of its own; what a page can hold is not
/// more than before.
#[test]
fn each_call_has_the_limits_of_a_handler() {
    let small = text("body-end", "a");
    let many = vec![small.as_str(); 17];
    let event = viewed(1);
    let sandbox = emitting(&[("acme/shop", &[&event, &event])]);
    let sandbox = making(sandbox, "acme/tips", &many);
    let plugins = [
        shop("acme/shop", &["request.received"]),
        counter("acme/tips"),
    ];
    let bus = bus(&plugins, sandbox, Mode::Serving);
    let (page, _) = visit(&bus, "/a/");
    let once = [vec![Ok(()); 16], vec![Err(ProposalRefusal::TooMany)]].concat();
    assert_eq!(bus.sandbox().answers(), [once.clone(), once].concat());
    let html = format!("<head></head><body>{}</body>", "a".repeat(32));
    assert_eq!(page.html, html);
}
