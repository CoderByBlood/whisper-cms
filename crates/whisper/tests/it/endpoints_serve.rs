//! Process tests of services that call endpoints of plugins (specs/027-plugin-endpoints US1).

use serde_json::{Value, json};
use testkit::http::Reply;
use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};

use crate::callers::{SHOP, call, endpoint, plugin, post};
use crate::proposals::{RequestReceived, insert, plugin as proposer, site};
use crate::serving::Serving;
use crate::themes::{THEME, configuration};

const TOLD: Handling<'_> =
    Handling::saying(r#"{"status":200,"type":"application/json"}"#, Said::Request);
const TAKEN: Handling<'_> = Handling::saying(
    r#"{"status":202,"type":"text/plain","headers":[["Retry-After","9"]]}"#,
    Said::Bytes(b"thanks"),
);

/// A shop with an address for orders, which tells what it is given, one that gives back messages, and
/// one for reading.
fn shop() -> Package {
    let tables = [
        endpoint(
            "echo",
            "POST",
            "echo",
            "largest_message = 1048576\nheaders = [\"X-Kind\"]",
        ),
        endpoint(
            "order",
            "POST",
            "orders/{number}",
            "headers = [\"X-Kind\", \"Content-Type\"]\nlargest_message = 100",
        ),
        endpoint("thanks", "GET", "thanks", ""),
    ];
    let echo = Handling::saying(r#"{"status":200,"type":"image/png"}"#, Said::Message);
    plugin("acme/shop", &tables.concat(), &[echo, TOLD, TAKEN])
}

fn json_of(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap_or_default()
}

/// Scenarios 1 and 4: the handler is given the request, and the caller its answer.
#[test]
fn a_service_reaches_the_handler_and_gets_its_answer() {
    let server = Serving::start(&site(&[("acme/shop", &shop())]), &[]);
    let target = format!("{SHOP}orders/17?q=a%20b&q=c");
    let headers = [
        ("Content-Type", "application/x-order"),
        ("x-kind", "paid"),
        ("Cookie", "session=hush"),
        ("X-Other", "hush"),
    ];
    let reply = call(server.address, "POST", &target, &headers, b"order 17");
    assert_eq!(reply.status, 200, "{}", server.log());
    let mut told = json_of(&reply);
    let moment = told.as_object_mut().and_then(|told| told.remove("moment"));
    assert!(moment.is_some_and(|moment| moment.is_string()));
    let expected = json!({
        "endpoint": "order",
        "headers": { "content-type": "application/x-order", "x-kind": "paid" },
        "message": 8,
        "method": "POST",
        "path": "/_whisper/plugins/acme/shop/orders/17",
        "query": { "q": ["a b", "c"] },
        "segments": { "number": "17" },
    });
    assert_eq!(told, expected);
    // Its bytes are those that were sent.
    let message: Vec<u8> = (0..=255).cycle().take(1 << 20).collect();
    let reply = post(server.address, &format!("{SHOP}echo"), &message);
    assert_eq!((reply.status, reply.body == message), (200, true));
    let reply = server.get(&format!("{SHOP}thanks"));
    assert_eq!((reply.status, reply.text()), (202, "thanks".to_owned()));
    assert_eq!(reply.header("retry-after"), Some("9"));
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let log = server.log();
    assert!(!log.contains("hush") && !log.contains("a%20b"), "{log}");
}

/// Scenarios 2, 3, and 5.
#[test]
fn what_no_endpoint_is_for_is_refused_by_the_server() {
    let server = Serving::start(&site(&[("acme/shop", &shop())]), &[]);
    let order = format!("{SHOP}orders/17");
    let reply = server.get(&order);
    assert_eq!((reply.status, reply.header("allow")), (405, Some("POST")));
    let reply = post(server.address, &format!("{SHOP}thanks"), b"");
    assert_eq!(reply.status, 405);
    assert_eq!(reply.header("allow"), Some("GET, HEAD"));
    let none = [
        SHOP.to_owned(),
        format!("{SHOP}orders"),
        format!("{order}/more"),
        "/_whisper/plugins/acme/none/thanks".to_owned(),
        "/_whisper/none".to_owned(),
    ];
    for target in &none {
        for method in ["GET", "POST", "DELETE"] {
            let reply = call(server.address, method, target, &[], b"");
            assert_eq!(reply.status, 404, "{method} {target}");
            // The page is the server's own, and not the theme's.
            assert!(!reply.text().contains("<textarea>"), "{}", reply.text());
        }
    }
    assert_eq!(post(server.address, &order, &[b'a'; 100]).status, 200);
    assert_eq!(post(server.address, &order, &[b'a'; 101]).status, 413);
    // Elsewhere, nothing can be sent, as before.
    let reply = post(server.address, "/about/", b"");
    assert_eq!(reply.status, 405);
    assert_eq!(reply.header("allow"), Some("GET, HEAD"));
}

/// The addresses are at the top of the host, also when the site is not.
#[test]
fn a_site_in_a_folder_has_its_endpoints_at_the_top() {
    let site = site(&[("acme/shop", &shop())]);
    let toml = configuration(Some(THEME));
    let toml = toml
        .replace("http://localhost:8080/", "http://localhost:8080/blog/")
        .replace("\"/old/\"", "\"/blog/old/\"")
        .replace("\"/about/\"", "\"/blog/about/\"");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::start(&site, &[]);
    assert_eq!(server.get("/blog/about/").status, 200, "{}", server.log());
    let reply = post(server.address, &format!("{SHOP}orders/1"), b"");
    assert_eq!(json_of(&reply)["path"], format!("{SHOP}orders/1"));
    let reply = post(server.address, &format!("/blog{SHOP}orders/1"), b"");
    assert_eq!(reply.status, 405);
}

/// FR-028: a plugin made for an earlier version of the host interface does what it did.
#[test]
fn a_plugin_made_before_endpoints_works_beside_them() {
    let notice = insert("body-end", r#""html":"<p>Before</p>""#);
    let before = proposer("acme/before", &[(RequestReceived, &notice)]);
    let site = site(&[("acme/before", &before), ("acme/shop", &shop())]);
    let server = Serving::start(&site, &[]);
    let page = server.get_in_time("/about/", |page| page.text().contains("<p>Before</p>"));
    assert!(
        page.text().contains("<p>Before</p></body>"),
        "{}",
        page.text()
    );
    assert_eq!(server.get(&format!("{SHOP}thanks")).text(), "thanks");
}
