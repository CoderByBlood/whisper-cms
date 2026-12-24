//! Process tests of plugins that call services (specs/028-outbound-network US1).

use std::time::{Duration, Instant};

use testkit::packages::services::Calling;
use testkit::service::Answering;

use crate::proposals::{RequestReceived, insert, plugin as proposer, site};
use crate::services::{SENT, declared, head, plugin, received, service};
use crate::serving::Serving;

/// Scenarios 1 and 2.
#[test]
fn a_plugin_calls_a_service_and_is_told_its_answer() {
    let answer = Answering::with("202 Accepted", "X-Id: 7\r\n", b"taken, thanks");
    let (mail, host) = service(vec![answer]);
    let more = r#""headers":[["Content-Type","text/plain"]],"note":"order 17""#;
    let head = head(&host, "POST", "/v1/send?draft=0", more);
    let calling = Calling {
        at_events: &[(SENT, &[(&head, b"Your order")])],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    assert_eq!(server.get("/about/").status, 200);
    let calls = received(&mail, 1);
    let call = calls.first().expect("no call");
    assert_eq!(call.line, "POST /v1/send?draft=0 HTTP/1.1");
    assert_eq!(call.message, b"Your order");
    assert_eq!(call.header("content-type"), ["text/plain"]);
    assert_eq!(call.header("user-agent"), ["WhisperCMS (acme/shop)"]);
    assert_eq!(call.header("host"), [host.as_str()]);

    let log = server.log_with(&["order 17", "taken, thanks"]);
    for part in [r#"\"status\":202"#, r#"[\"x-id\",\"7\"]"#, "taken, thanks"] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    assert_eq!(log.matches("order 17").count(), 1, "{log}");
    assert_eq!(mail.received().len(), 1);
}

/// Scenario 3.
#[test]
fn a_plugin_is_told_that_a_call_failed() {
    let garbage = Answering::Say(vec![b"220 mail ready\r\n".to_vec()], Duration::ZERO);
    let (_mail, host) = service(vec![garbage]);
    let head = head(&host, "GET", "/", r#""note":"order 17""#);
    let calling = Calling {
        at_events: &[(SENT, &[(&head, b"")])],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let _ = server.get("/about/");
    let log = server.log_with(&["bad-answer"]);
    assert!(log.contains(r#"\"failure\":\"bad-answer\""#), "{log}");
    assert_eq!(log.matches("order 17").count(), 1, "{log}");
}

/// Scenario 4, with handlers before the answer is made. A plugin made before this feature is beside it
/// (FR-033).
#[test]
fn nobody_waits_for_a_call() {
    let (silent, host) = service(vec![Answering::Silent]);
    let head = head(&host, "GET", "/", "");
    let calling = Calling {
        at_events: &[(RequestReceived.number(), &[(&head, b""), (&head, b"")])],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let notice = insert("body-end", r#""html":"<p>Before</p>""#);
    let before = proposer("acme/before", &[(RequestReceived, &notice)]);
    let site = site(&[("acme/before", &before), ("acme/shop", &shop)]);
    let server = Serving::start(&site, &[]);
    for _ in 0..3 {
        let began = Instant::now();
        let page = server.get_in_time("/about/", |page| page.text().contains("<p>Before</p>"));
        assert!(page.text().contains("<p>Before</p>"), "{}", page.text());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
    assert_eq!(received(&silent, 4).len(), 4, "{}", server.log());
}

/// A chain: what comes of one call can lead to the next, five times.
#[test]
fn an_answer_can_lead_to_the_next_call() {
    let (mail, host) = service(vec![Answering::Echo]);
    let first = head(&host, "GET", "/first", "");
    let next = head(&host, "GET", "/next", "");
    let calling = Calling {
        at_events: &[(SENT, &[(&first, b"")])],
        at_outcomes: &[(&next, b"")],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let _ = server.get("/about/");
    let log = server.log_with(&["reason=\"chain\""]);
    assert!(log.contains("reason=\"chain\""), "{log}");
    let lines: Vec<_> = mail.received().into_iter().map(|one| one.line).collect();
    let next = "GET /next HTTP/1.1";
    assert_eq!(lines, ["GET /first HTTP/1.1", next, next, next, next]);
}
