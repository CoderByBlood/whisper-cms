//! Process tests of endpoints that tell other plugins (specs/027-plugin-endpoints US6).

use domain::extension::{Capability, EventName, Need};
use testkit::http::Connection;
use testkit::packages::Package;
use testkit::packages::modules::{self, Handling, Said};

use crate::callers::{SHOP, endpoint, plugin, post};
use crate::events::by_whom;
use crate::extensions::acme;
use crate::proposals::{insert, site};
use crate::serving::Serving;
use crate::tellers::{OF_A_PLUGIN, VIEWED, counter, viewed};

const TOLD: &str = r#"{"event":"acme/shop:product.viewed","data":{"price":9.0}}"#;

/// A shop whose endpoint emits [`viewed`] and answers; `fails` then crashes, and `lies` gives an
/// answer that is not permitted.
fn shop() -> Package {
    let tables = [
        endpoint("fails", "POST", "fails", ""),
        endpoint("lies", "POST", "lies", ""),
        endpoint("paid", "POST", "paid", ""),
        VIEWED.to_owned(),
    ];
    let event = viewed(9);
    let emits = [&*event];
    let good = Handling {
        emits: &emits,
        ..Handling::saying(
            r#"{"status":200,"type":"text/plain"}"#,
            Said::Bytes(b"thanks"),
        )
    };
    let fails = Handling {
        end: "unreachable",
        ..good
    };
    let lies = Handling {
        head: r#"{"status":200,"type":"text/html"}"#,
        ..good
    };
    plugin("acme/shop", &tables.concat(), &[fails, lies, good])
}

/// Scenarios 1 and 2, also when the caller does not wait for the answer.
#[test]
fn a_subscriber_hears_what_a_good_handler_emitted_and_nothing_else() {
    let site = site(&[
        ("acme/shop", &shop()),
        ("acme/stats", &counter("acme/stats")),
    ]);
    let server = Serving::start(&site, &[]);
    let call = |name: &str| post(server.address, &format!("{SHOP}{name}"), b"order 17");
    assert_eq!(call("fails").status, 500);
    assert_eq!(call("lies").status, 500);
    let reply = call("paid");
    assert_eq!((reply.status, reply.text()), (200, "thanks".to_owned()));
    let expected = ("acme/stats".to_owned(), TOLD.to_owned());
    let log = server.log_with(&["extension=acme/stats text="]);
    assert_eq!(by_whom(&log), std::slice::from_ref(&expected), "{log}");
    assert!(!log.contains("order 17"), "{log}");

    let head = format!("POST {SHOP}paid HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1\r\n\r\na");
    let left = Connection::open(server.address).and_then(|mut one| one.send(&head));
    assert!(left.is_ok());
    // Whoever left at once may be gone before the server read anything, so another comes after.
    assert_eq!(call("paid").status, 200);
    let told = by_whom(&server.log_with(&[]));
    assert!(told.iter().all(|one| *one == expected), "{told:?}");
}

/// Scenarios 3 and 4: others learn the address and the status, and neither the query nor the message;
/// and nobody changes the answer.
#[test]
fn others_see_the_request_without_its_query_and_change_nothing() {
    let events = [EventName::RequestReceived, EventName::ResponseAnswering];
    let notice = insert("body-end", r#""html":"<p>Changed</p>""#);
    let mut actions = vec![(OF_A_PLUGIN, "response", notice.as_str())];
    for event in events {
        actions.push((event.number(), "echo", ""));
        actions.push((event.number(), "response", &notice));
    }
    let watcher = Package::plugin("acme/watcher", "1.0.0")
        .subscribing(&events.map(EventName::as_str))
        .with("module.wasm", &modules::acting(&actions, ""))
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Required)
        .requesting(Capability::ProposeResponses, Need::Required)
        .stating(crate::tellers::COUNTS)
        .signed(&acme());
    let watcher = watcher.unwrap();
    let site = site(&[("acme/shop", &shop()), ("acme/watcher", &watcher)]);
    let server = Serving::start(&site, &["--development"]);
    let reply = post(
        server.address,
        &format!("{SHOP}paid?token=hush"),
        b"secret-17",
    );
    assert_eq!((reply.status, reply.text()), (200, "thanks".to_owned()));
    let handlers = reply.header("x-whisper-handlers").unwrap_or_default();
    assert!(
        handlers.contains("acme/shop endpoint completed"),
        "{handlers}"
    );
    let proposals = reply.header("x-whisper-proposals").unwrap_or_default();
    assert!(!proposals.contains("applied"), "{proposals}");
    let log = server.log_with(&[r#"\"status\":200"#]);
    let heard = by_whom(&log);
    let received = heard.first().map(|(_, text)| text.as_str());
    let received = received.unwrap_or_default();
    assert!(
        received.contains("/_whisper/plugins/acme/shop/paid"),
        "{log}"
    );
    assert!(!log.contains("hush") && !log.contains("secret-17"), "{log}");
}
