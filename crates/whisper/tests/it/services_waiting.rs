//! Process tests of endpoints that wait for a service before they answer
//! (specs/028-outbound-network US5).

use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Reply;
use testkit::packages::Package;
use testkit::packages::services::{Calling, Made};
use testkit::service::Answering;

use crate::callers::{endpoint, post};
use crate::proposals::{RequestReceived, site};
use crate::services::{declared, head, plugin, received, service};
use crate::serving::Serving;

const HOOK: &str = "/_whisper/plugins/acme/shop/hook";

/// The shop, whose endpoint hands over `calls` and waits for `waits`, with this table for `host`.
fn shop(host: &str, more: &str, calls: &[Made<'_>], waits: &[Made<'_>]) -> Package {
    let calling = Calling {
        at_endpoints: Some(calls),
        waits,
        ..Calling::default()
    };
    let tables = declared(host, more) + &endpoint("hook", "POST", "hook", "");
    plugin("acme/shop", &tables, &calling)
}

fn serve(shop: &Package) -> Serving {
    Serving::start(&site(&[("acme/shop", shop)]), &[])
}

fn text(reply: &Reply) -> String {
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.text()
}

/// Scenario 1.
#[test]
fn an_endpoint_answers_with_what_the_service_said() {
    let (pay, host) = service(vec![Answering::Echo]);
    let check = head(&host, "POST", "/check", r#""note":"order 17""#);
    let shop = shop(&host, "wait = true", &[], &[(&check, b"is it paid?")]);
    let server = serve(&shop);
    let text = text(&post(server.address, HOOK, b""));
    assert!(text.starts_with("0{"), "{text}");
    assert!(text.contains(r#""status":200"#), "{text}");
    assert!(text.ends_with("POST /check\nis it paid?"), "{text}");
    assert_eq!(pay.received().len(), 1);
}

/// Scenario 2: the handler can call, and not wait.
#[test]
fn a_plugin_that_may_only_call_does_not_wait() {
    let (pay, host) = service(vec![Answering::Echo]);
    let (call, check) = (
        head(&host, "GET", "/later", ""),
        head(&host, "GET", "/now", ""),
    );
    let shop = shop(&host, "wait = true", &[(&call, b"")], &[(&check, b"")]);
    let site = site(&[("acme/shop", &shop)]);
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
         capabilities = [\"call-services\", \"serve-endpoints\"]\n\
         services = [{{ host = \"{host}\", internal = true, encrypted = false }}]\n"
    );
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let server = Serving::start(&site, &[]);
    assert_eq!(text(&post(server.address, HOOK, b"")), "02");
    let lines: Vec<_> = received(&pay, 1).into_iter().map(|one| one.line).collect();
    assert_eq!(lines, ["GET /later HTTP/1.1"]);
}

/// Scenario 3.
#[test]
fn a_handler_is_told_that_a_service_does_not_answer_in_time() {
    let (_silent, host) = service(vec![Answering::Silent]);
    let check = head(&host, "GET", "/", "");
    let shop = shop(&host, "wait = true", &[], &[(&check, b""), (&check, b"")]);
    let server = serve(&shop);
    let began = Instant::now();
    let text = text(&post(server.address, HOOK, b""));
    assert!(began.elapsed() >= Duration::from_millis(2_500));
    // The second is refused, as the time is used up.
    assert!(text.starts_with("08{"), "{text}");
    assert!(text.contains(r#""failure":"timed-out""#), "{text}");
    let log = server.log_with(&["reason=\"time\""]);
    assert!(log.contains("reason=\"time\""), "{log}");
}

/// Scenario 4.
#[test]
fn others_are_answered_while_handlers_wait() {
    let (silent, host) = service(vec![Answering::Silent]);
    let check = head(&host, "GET", "/", "");
    let waits = shop(&host, "wait = true", &[], &[(&check, b"")]);
    let hook = endpoint("hook", "POST", "hook", "");
    let quick = Calling {
        at_endpoints: Some(&[]),
        ..Calling::default()
    };
    let quick = plugin("acme/quick", &(declared(&host, "") + &hook), &quick);
    let server = Serving::start(&site(&[("acme/quick", &quick), ("acme/shop", &waits)]), &[]);
    let address = server.address;
    thread::scope(|scope| {
        let callers = [(); 2].map(|()| scope.spawn(move || post(address, HOOK, b"")));
        assert_eq!(received(&silent, 2).len(), 2, "{}", server.log());
        // A third is refused, and goes on.
        assert!(text(&post(address, HOOK, b"")).starts_with('5'));
        assert_eq!(server.get("/about/").status, 200);
        assert_eq!(
            post(address, "/_whisper/plugins/acme/quick/hook", b"").status,
            200
        );
        assert!(
            callers.iter().all(|caller| !caller.is_finished()),
            "both still wait"
        );
        for caller in callers {
            assert!(text(&caller.join().expect("it failed")).starts_with('0'));
        }
    });
}

/// Scenario 5, for the handler of a visitor's request.
#[test]
fn a_page_never_waits_for_a_service() {
    let (pay, host) = service(vec![Answering::Echo]);
    let check = head(&host, "GET", "/", "");
    let calling = Calling {
        at_events: &[(RequestReceived.number(), &[])],
        waits: &[(&check, b"")],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, "wait = true"), &calling);
    let server = serve(&shop);
    assert_eq!(server.get("/about/").status, 200);
    let log = server.log_with(&["wait"]);
    assert!(log.contains("wait"), "{log}");
    assert!(log.contains("phase"), "{log}");
    assert_eq!(pay.received().len(), 0);
}
