//! Process tests of plugins that propose something when another tells them
//! (specs/081-plugin-events US6).

use domain::extension::EventName;
use testkit::packages::{Package, modules};

use crate::plugin_events_grants::grants;
use crate::proposals::{insert, site};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::tellers::{COUNTS, OF_A_PLUGIN, VIEWED, plugin, viewed};

/// A shop that tells at `event`, and a plugin that then proposes `proposal`.
fn told_at(event: EventName, proposal: &str) -> Site {
    let viewed = viewed(1);
    let emitting = modules::acting(&[(event.number(), "emit", &viewed)], "");
    let shop = plugin("acme/shop", &[event.as_str()], VIEWED, &emitting);
    let proposing = modules::acting(&[(OF_A_PLUGIN, "response", proposal)], "");
    let tips: Package = plugin("acme/tips", &[], COUNTS, &proposing);
    site(&[("acme/shop", &shop), ("acme/tips", &tips)])
}

/// Scenario 1, and what a developer is shown.
#[test]
fn a_notice_of_a_subscriber_is_on_the_page() {
    let notice = insert("body-end", r#""html":"<p>Others liked</p>""#);
    for event in [EventName::ContentResolved, EventName::ResponseAnswering] {
        let server = Serving::start(&told_at(event, &notice), &["--development"]);
        let reply = server.get("/about/");
        let text = reply.text();
        assert!(text.contains("<p>Others liked</p></body>"), "{text}");
        let handlers = reply.header("x-whisper-handlers").unwrap();
        let ran = "acme/tips acme/shop:product.viewed completed ";
        assert!(handlers.contains(ran), "{handlers}");
        let proposals = reply.header("x-whisper-proposals");
        assert_eq!(proposals, Some("acme/tips html body-end applied"));
    }
}

/// Scenario 1: without the right to propose, a subscriber is told and changes nothing.
#[test]
fn a_subscriber_that_may_not_propose_changes_nothing() {
    let notice = insert("body-end", r#""html":"<p>Others liked</p>""#);
    let site = told_at(EventName::ContentResolved, &notice);
    let policy = grants(&[
        ("acme/shop", &["observe-requests", "emit-events"]),
        ("acme/tips", &["observe-requests"]),
    ]);
    site.commit("main", &[("policy/grants.toml", policy.as_bytes())]);
    let server = Serving::start(&site, &["--development"]);
    let reply = server.get("/about/");
    assert!(!reply.text().contains("Others liked"));
    assert_eq!(reply.header("x-whisper-proposals"), None);
    let handlers = reply.header("x-whisper-handlers").unwrap();
    let ran = "acme/tips acme/shop:product.viewed completed ";
    assert!(handlers.contains(ran), "{handlers}");
}

/// Scenarios 1 and 2: a status changes the answer, and a redirect after the page was made does not.
#[test]
fn a_status_is_in_time_and_a_late_redirect_is_not() {
    let server = Serving::start(
        &told_at(EventName::RequestReceived, r#"{"status":410}"#),
        &[],
    );
    assert_eq!(server.get("/about/").status, 410);
    server.kill();
    let away = r#"{"redirect":"/"}"#;
    let site = told_at(EventName::ResponseAnswering, away);
    let server = Serving::start(&site, &["--development"]);
    let reply = server.get("/about/");
    assert_eq!(reply.status, 200);
    let proposals = reply.header("x-whisper-proposals");
    assert_eq!(proposals, Some("acme/tips refused:too-late"));
}

/// Scenario 3.
#[test]
fn nothing_can_be_proposed_once_the_answer_is_sent() {
    let notice = insert("body-end", r#""html":"<p>Late</p>""#);
    for event in [EventName::ResponseSent, EventName::SystemStarted] {
        let server = Serving::start(&told_at(event, &notice), &[]);
        let reply = server.get("/about/");
        assert!(!reply.text().contains("Late"));
        let log = server.log_with(&["its phase does not allow"]);
        assert!(log.contains("extension=acme/tips"), "{log}");
    }
}
