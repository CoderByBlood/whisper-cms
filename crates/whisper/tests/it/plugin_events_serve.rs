//! Process tests of plugins that tell each other what happened (specs/081-plugin-events US1).

use testkit::packages::modules;

use crate::events::by_whom;
use crate::proposals::{RequestReceived, insert, plugin as proposer, site};
use crate::serving::Serving;
use crate::tellers::{OF_A_PLUGIN, counter, plugin, shop, viewed};

const TOLD: &str = r#"{"event":"acme/shop:product.viewed","data":{"price":9.5}}"#;

/// Scenarios 1 to 4, and FR-028: a plugin made before plugins had events does what it did.
#[test]
fn each_subscriber_is_told_once_in_order_and_what_does_not_fit_is_refused() {
    let good = viewed(9).replace(":9}", ":9.5}");
    let bad = r#"{"event":"product.viewed","data":{"product":"secret-7"}}"#;
    let shop = shop("acme/shop", &[bad, &good], "");
    let [first, second] = ["acme/a", "acme/z"].map(counter);
    let notice = insert("body-end", r#""html":"<p>Before</p>""#);
    let before = proposer("acme/before", &[(RequestReceived, &notice)]);
    let site = site(&[
        ("acme/shop", &shop),
        ("acme/z", &second),
        ("acme/a", &first),
        ("acme/before", &before),
    ]);
    let server = Serving::start(&site, &[]);
    let page = server.get("/about/");
    assert!(
        page.text().contains("<p>Before</p></body>"),
        "{}",
        page.text()
    );
    let log = server.log_with(&["extension=acme/z text="]);
    let expected = [("acme/a", TOLD), ("acme/z", TOLD)];
    let expected = expected.map(|(id, text)| (id.to_owned(), text.to_owned()));
    assert_eq!(by_whom(&log), expected, "{log}");
    let refused = log
        .lines()
        .find(|line| line.contains("an event of a plugin was refused"));
    let refused = refused.unwrap_or_default();
    assert!(refused.contains("extension=acme/shop"), "{log}");
    assert!(refused.contains("reason=\"values\""), "{log}");
    // A value is only in what a plugin itself writes to the log.
    assert!(!log.contains("secret-7"), "{log}");
}

/// Scenario 3, and an event that everyone may emit without anyone listening.
#[test]
fn an_event_without_a_subscriber_changes_nothing() {
    let [with, without] = [true, false].map(|emits| {
        let event = viewed(1);
        let events: &[&str] = if emits { &[&event] } else { &[] };
        let site = site(&[("acme/shop", &shop("acme/shop", events, ""))]);
        let server = Serving::start(&site, &[]);
        let page = server.get("/about/");
        (page.status, page.text(), by_whom(&server.log()))
    });
    assert_eq!(with, without);
    assert_eq!(with.0, 200);
}

/// Scenario 5.
#[test]
fn nothing_is_told_of_what_a_handler_emitted_that_failed() {
    let shop = shop("acme/shop", &[&viewed(1)], "unreachable");
    // It also handles an event after that of the shop, so its line shows that nothing came before.
    let resolved = [(OF_A_PLUGIN, "echo", ""), (3, "echo", "")];
    let module = modules::acting(&resolved, "");
    let tables = crate::tellers::COUNTS;
    let last = plugin("acme/z", &["response.answering"], tables, &module);
    let site = site(&[("acme/shop", &shop), ("acme/z", &last)]);
    let server = Serving::start(&site, &[]);
    assert_eq!(server.get("/about/").status, 200);
    let log = server.log_with(&["extension=acme/z text="]);
    let said = by_whom(&log);
    assert_eq!(said.len(), 1, "{log}");
    assert!(said[0].1.starts_with("{\"status\":200"), "{log}");
    assert!(
        log.contains("an invocation of an extension failed"),
        "{log}"
    );
}
