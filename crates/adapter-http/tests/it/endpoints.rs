//! Contract tests of requests to endpoints of plugins (specs/027-plugin-endpoints contracts/http.md):
//! what refuses them, in which order, and what is sent of an answer.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use adapter_http::Limits;
use application::extensions::EndpointOutcome;
use domain::configuration::BaseAddress;
use domain::endpoint::{EndpointAnswer, WrittenEndpoint, WrittenProof};
use domain::ingress::{CorsRule, CorsRules, RateLimit};
use domain::proof::{Form, ProofKey, ProofKind};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::endpoints::registered;
use testkit::fakes::{Doing, Driven, FakeRequestPhases, Gate};
use testkit::http::{Connection, Reply};

use crate::ingress::{address, request};
use crate::rate_limit::direct;
use crate::support::{Encrypted, HOST, OTHER_HOST, Rules, Running, limits, rules};

/// Where the endpoints of the plugin are.
pub const PLACE: &str = "/_whisper/plugins/acme/shop/";
const SECRET: &str = "the-secret-of-a-service";
const AS_SITE: &str = "Host: example.com";

/// An endpoint with this method and path.
pub fn written(method: &'static str, path: &'static str) -> WrittenEndpoint<'static> {
    WrittenEndpoint {
        method: Some(method),
        path: Some(path),
        ..WrittenEndpoint::default()
    }
}

/// The answer that a plugin gives with this head and content.
pub fn answered(head: &str, content: &[u8]) -> EndpointOutcome {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let answer = EndpointAnswer::parse(head.as_bytes(), content.to_vec(), &base);
    EndpointOutcome::Answered(answer.unwrap())
}

/// The phases of a server with some endpoints, whose handlers say `thanks`.
pub fn phases(secret: Option<&str>) -> FakeRequestPhases {
    let proof = |signature, token| WrittenProof {
        signature,
        token,
        secret: Some("signing"),
    };
    let all = [
        ("calendar", written("GET", "events.ics")),
        ("both-get", written("GET", "both")),
        ("both-post", written("POST", "both")),
        (
            "small",
            WrittenEndpoint {
                largest_message: Some(1_024),
                ..written("POST", "small")
            },
        ),
        (
            "large",
            WrittenEndpoint {
                largest_message: Some(1 << 20),
                ..written("POST", "large/{number}")
            },
        ),
        (
            "signed",
            WrittenEndpoint {
                proof: Some(proof(Some("github"), None)),
                ..written("POST", "signed")
            },
        ),
        (
            "stripe",
            WrittenEndpoint {
                proof: Some(proof(Some("stripe"), None)),
                ..written("POST", "stripe")
            },
        ),
        (
            "token",
            WrittenEndpoint {
                proof: Some(proof(None, Some("X-Token"))),
                ..written("POST", "token")
            },
        ),
        (
            "token-get",
            WrittenEndpoint {
                proof: Some(proof(None, Some("X-Token"))),
                ..written("GET", "token")
            },
        ),
    ];
    let phases = FakeRequestPhases::registering(registered("acme/shop", &all, secret).unwrap());
    phases.serve(answered(r#"{"type":"text/plain"}"#, b"thanks"));
    phases
}

/// A caller who asks the endpoint `small`, and has no answer yet.
pub fn start(site: &Running) -> Connection {
    let mut caller = Connection::open(site.address).unwrap();
    let line = format!("POST {PLACE}small HTTP/1.1");
    let headers = [AS_SITE, "Content-Length: 0"];
    caller.send(&request(&line, &headers)).unwrap();
    caller
}

fn site() -> Running {
    Running::serving(rules(), limits(), phases(Some(SECRET)))
}

/// The answer to `method` at `path` of the plugin, with `headers` and a message.
fn send(site: &Running, method: &str, path: &str, headers: &[&str], message: &[u8]) -> Reply {
    let line = format!("{method} {PLACE}{path} HTTP/1.1");
    let length = format!("Content-Length: {}", message.len());
    let headers = [&[AS_SITE, &length], headers].concat();
    let mut connection = Connection::open(site.address).unwrap();
    let text = request(&line, &headers);
    connection
        .send_bytes(&[text.as_bytes(), message].concat())
        .unwrap();
    if method == "HEAD" {
        connection.head().unwrap()
    } else {
        connection.answer().unwrap()
    }
}

/// How many requests reached a handler.
pub fn served(site: &Running) -> usize {
    let driven = site.phases.driven();
    let served = driven
        .iter()
        .filter(|one| matches!(one, Driven::Served(..)));
    served.count()
}

/// Checks that `reply` is a page of the server that says nothing of the plugin.
fn is_the_servers(reply: &Reply, status: u16) {
    assert_eq!(reply.status, status);
    let text = reply.text();
    assert!(text.starts_with("<!doctype html>"), "{text}");
    for word in ["acme", "shop", "plugin", "secret", "sign"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
}

/// FR-007 and SC-007.
#[test]
fn everything_else_below_the_servers_own_is_the_same_plain_404_for_every_method() {
    let site = site();
    let mut seen = Vec::new();
    for path in [
        "/_whisper",
        "/_whisper/",
        "/_Whisper/other",
        "/%5Fwhisper/other",
        "/_whisper/plugins/acme/shop",
        "/_whisper/plugins/acme/shop/none",
        "/_whisper/plugins/acme/other/events.ics",
        "/_whisper/plugins/acme/shop/large/%FF",
        "/_whisper/health/more",
    ] {
        for method in ["GET", "POST", "PUT", "DELETE", "OPTIONS", "BREW"] {
            let mut reply = site.raw(&request(&format!("{method} {path} HTTP/1.1"), &[AS_SITE]));
            is_the_servers(&reply, 404);
            // The clock goes on between two requests.
            reply.headers.retain(|(name, _)| name != "date");
            seen.push(reply);
        }
    }
    seen.dedup();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!((site.asked(), site.phases.driven().len()), (0, 0));
    // Outside it, all is as before.
    assert_eq!(site.ask("POST", "/_whispers/", &[]).status, 405);
    assert_eq!(site.ask("POST", "/_whisper/health", &[]).status, 405);
    assert_eq!(site.get("/_whisper/health").status, 200);
}

#[test]
fn another_method_is_told_those_that_there_are() {
    let site = site();
    for (path, method, allow) in [
        ("events.ics", "POST", "GET, HEAD"),
        ("small", "GET", "POST"),
        ("small/", "OPTIONS", "POST"),
        ("both", "PUT", "GET, HEAD, POST"),
    ] {
        let reply = send(&site, method, path, &[], b"");
        is_the_servers(&reply, 405);
        assert_eq!(reply.header("allow"), Some(allow), "{method} {path}");
    }
    assert_eq!(site.phases.driven(), []);
}

/// Every check of ingress is before the endpoint (FR-008).
#[test]
fn an_endpoint_is_no_way_around_the_checks() {
    let site = site();
    let long = format!("POST {PLACE}small?{} HTTP/1.1", &address(8_192)[1..]);
    let line = format!("POST {PLACE}small HTTP/1.1");
    let origin = "Origin: https://a.example";
    for (line, headers, status) in [
        (&line, &[][..], 400),
        (&line, &[AS_SITE, AS_SITE], 400),
        (&line, &[AS_SITE, origin, origin], 400),
        (&long, &[AS_SITE], 414),
        (&line, &[AS_SITE, "Content-Length: 1048577"], 413),
    ] {
        assert_eq!(site.raw(&request(line, headers)).status, status);
    }
    assert_eq!(site.phases.driven(), []);
    let few = Rules {
        rate_limit: RateLimit::new(1, Some(1)).ok(),
        ..direct(rules())
    };
    let site = Running::serving(few, limits(), phases(None));
    assert_eq!(send(&site, "POST", "small", &[], b"a").status, 200);
    let refused = send(&site, "POST", "small", &[], b"a");
    is_the_servers(&refused, 429);
    assert!(refused.header("retry-after").is_some());
    assert_eq!(served(&site), 1);
}

#[test]
fn a_browsers_question_in_advance_is_answered_without_the_plugin() {
    let site = site();
    let asks = [
        "Origin: https://a.example",
        "Access-Control-Request-Method: POST",
    ];
    assert_eq!(send(&site, "OPTIONS", "small", &asks, b"").status, 204);
    assert_eq!(site.phases.driven(), []);
}

#[test]
fn hosts_and_the_port_that_only_redirects_are_as_everywhere() {
    let site = Encrypted::serving(rules(), limits(), phases(None));
    let ask = |method: &str, host: &str| {
        let line = format!("{method} {PLACE}both?a=1 HTTP/1.1");
        request(&line, &[&format!("Host: {host}")])
    };
    assert_eq!(site.raw(&ask("POST", HOST)).status, 200);
    is_the_servers(&site.raw(&ask("POST", "elsewhere.example")), 421);
    // What was sent to another host of the site is sent again to the right one.
    let whole = format!("https://example.com{PLACE}both?a=1");
    for (method, status) in [("GET", 301), ("POST", 308)] {
        let reply = site.raw(&ask(method, OTHER_HOST));
        assert_eq!(reply.status, status);
        assert_eq!(reply.header("location"), Some(whole.as_str()));
    }
    let plain = |method: &str| {
        let mut connection = Connection::open(site.plain).unwrap();
        connection.send(&ask(method, HOST)).unwrap();
        connection.answer().unwrap()
    };
    assert_eq!(plain("GET").header("location"), Some(whole.as_str()));
    let refused = plain("POST");
    assert_eq!(
        (refused.status, refused.header("allow")),
        (405, Some("GET, HEAD"))
    );
    assert_eq!(served(&site.site), 1);
}

/// The handler is given what was asked, and the phases are not told the query (research R7).
#[test]
fn a_request_goes_through_the_phases_with_its_message() {
    let site = site();
    let reply = send(
        &site,
        "POST",
        "large/17?q=private",
        &["X-A: 1"],
        b"\0\xFF message",
    );
    assert_eq!((reply.status, reply.text().as_str()), (200, "thanks"));
    let driven = site.phases.after(1, Duration::from_secs(30));
    let kinds: Vec<_> = driven
        .iter()
        .map(|one| match one {
            Driven::Observed { request, item, .. } => {
                assert_eq!((request.method.as_str(), &request.query), ("POST", &None));
                assert_eq!(request.path, format!("{PLACE}large/17"));
                assert!(request.headers.contains(&("x-a".to_owned(), b"1".to_vec())));
                assert!(item.is_none());
                "observed"
            }
            Driven::Proposed(_) => "proposed",
            Driven::Served(_, asked) => {
                assert_eq!(asked.message(), b"\0\xFF message");
                assert_eq!(asked.plugin().to_string(), "acme/shop");
                let request = &asked.call().request;
                assert!(
                    request.contains(r#""query":{"q":["private"]}"#),
                    "{request}"
                );
                assert!(
                    request.contains(r#""segments":{"number":"17"}"#),
                    "{request}"
                );
                "served"
            }
            Driven::Answered(_, facts) => {
                assert_eq!(facts.status, 200);
                "answered"
            }
            Driven::Applied(_) => "applied",
            Driven::Finalized(_, sent) => {
                assert_eq!((sent.status, sent.bytes, sent.complete), (200, 6, true));
                "finalized"
            }
            Driven::Closing => "closing",
        })
        .collect();
    let expected = [
        "observed",
        "proposed",
        "served",
        "answered",
        "applied",
        "finalized",
    ];
    assert_eq!(kinds, expected);
    assert_eq!(site.asked(), 0);
}

#[test]
fn every_answer_has_the_headers_that_protect_visitors() {
    let site = site();
    let policy = "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox";
    for (head, content) in [
        (
            r#"{"type":"image/svg+xml","headers":[["X-Robots-Tag","noindex"]]}"#,
            &b"<svg/>"[..],
        ),
        (r#"{"status":204}"#, b""),
        (r#"{"redirect":"/thanks/?a=1"}"#, b""),
        (r#"{"status":503,"headers":[["Retry-After","9"]]}"#, b""),
    ] {
        site.phases.serve(answered(head, content));
        for method in ["GET", "POST"] {
            let reply = send(&site, method, "both", &[], b"");
            assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
            assert_eq!(reply.header("content-security-policy"), Some(policy));
            assert_eq!(reply.header("referrer-policy"), Some("no-referrer"));
            assert_eq!(reply.header("cache-control"), Some("no-store"));
            let mut names: Vec<_> = reply.headers.iter().map(|(name, _)| name).collect();
            names.sort();
            assert!(
                names.is_sorted_by(|a, b| a < b),
                "one is there twice: {names:?}"
            );
            assert_eq!(
                reply.header("etag").is_some(),
                method == "GET" && reply.status == 200
            );
            match reply.status {
                200 => {
                    let of = Some("image/svg+xml; charset=utf-8");
                    assert_eq!(reply.header("content-type"), of);
                    assert_eq!(reply.header("x-robots-tag"), Some("noindex"));
                }
                204 => assert_eq!(reply.header("content-length"), None),
                303 => assert_eq!(reply.header("location"), Some("/thanks/?a=1")),
                other => assert_eq!((other, reply.header("retry-after")), (503, Some("9"))),
            }
        }
    }
}

#[test]
fn an_answer_that_is_known_is_not_sent_again() {
    let site = site();
    let kept = r#"{"type":"text/calendar","headers":[["Cache-Control","max-age=60"]]}"#;
    site.phases.serve(answered(kept, b"BEGIN"));
    let first = send(&site, "GET", "events.ics", &[], b"");
    assert_eq!(first.header("cache-control"), Some("max-age=60"));
    let tag = first.header("etag").unwrap().to_owned();
    let known = format!("If-None-Match: W/{tag}");
    let again = send(&site, "GET", "events.ics", &[&known], b"");
    assert_eq!((again.status, again.body.len()), (304, 0));
    assert_eq!(again.header("etag"), Some(tag.as_str()));
    assert_eq!(again.header("content-type"), None);
    assert_eq!(again.header("cache-control"), Some("max-age=60"));
    // Another type of the same content is another answer, and with other headers it is the same.
    let other = r#"{"type":"text/calendar","headers":[["Cache-Control","max-age=9"]]}"#;
    site.phases.serve(answered(other, b"BEGIN"));
    assert_eq!(send(&site, "GET", "events.ics", &[&known], b"").status, 304);
    site.phases
        .serve(answered(r#"{"type":"text/plain"}"#, b"BEGIN"));
    assert_eq!(send(&site, "GET", "events.ics", &[&known], b"").status, 200);
    // Only the head of an answer to `HEAD`, for which the handler runs all the same.
    let before = served(&site);
    let head = send(&site, "HEAD", "events.ics", &[], b"");
    assert_eq!(
        (head.status, head.header("content-length")),
        (200, Some("5"))
    );
    assert_eq!(served(&site), before + 1);
}

#[test]
fn an_endpoint_of_a_proof_is_never_kept_by_anybody() {
    let site = site();
    let kept = r#"{"type":"text/plain","headers":[["Cache-Control","public, max-age=60"]]}"#;
    site.phases.serve(answered(kept, b"private"));
    let token = format!("X-Token: {SECRET}");
    let reply = send(&site, "GET", "token", &[&token], b"");
    assert_eq!(
        (reply.status, reply.header("cache-control")),
        (200, Some("no-store"))
    );
}

#[test]
fn other_websites_may_read_answers_as_everywhere() {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let everything = CorsRule::everyone(CorsRule::parse_path("/", &base).unwrap());
    let shared = Rules {
        cors: CorsRules::new(vec![everything]).unwrap(),
        ..rules()
    };
    let site = Running::serving(shared, limits(), phases(None));
    let reply = send(
        &site,
        "GET",
        "events.ics",
        &["Origin: https://a.example"],
        b"",
    );
    assert_eq!(reply.header("access-control-allow-origin"), Some("*"));
}

#[test]
fn a_developer_is_shown_what_ran() {
    let site = site();
    site.phases.doing(Doing {
        trace: vec![("x-whisper-handlers", "acme/shop endpoint".to_owned())],
        ..Doing::default()
    });
    let reply = send(&site, "POST", "small", &[], b"");
    assert_eq!(
        reply.header("x-whisper-handlers"),
        Some("acme/shop endpoint")
    );
}

/// US3 scenario 1: what went wrong is in the log alone.
#[test]
fn a_handler_that_fails_is_an_error_with_a_reference() {
    let site = site();
    site.phases.serve(EndpointOutcome::Failed {
        reason: "acme/shop had a secret trap".to_owned(),
    });
    let reply = send(&site, "POST", "small", &[], b"");
    is_the_servers(&reply, 500);
    assert!(reply.text().contains("Reference: "));
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let kept = site.phases.after(1, Duration::from_secs(30));
    assert!(
        kept.iter()
            .any(|one| matches!(one, Driven::Answered(_, facts) if facts.status == 500))
    );
}

/// A mistake of the server's own is one too, and gives the place back.
#[test]
fn a_panic_is_an_error_with_a_reference() {
    let limits = Limits {
        endpoint_places: 1,
        ..limits()
    };
    let rules = Rules {
        rate_limit: RateLimit::new(1_000, Some(1_000)).ok(),
        ..direct(rules())
    };
    let site = Running::serving(rules, limits, phases(Some(SECRET)));
    site.phases.panic_at_endpoints();
    for _ in 0..2 {
        let reply = send(&site, "POST", "small", &[], b"");
        is_the_servers(&reply, 500);
        assert!(reply.text().contains("Reference: "));
    }
}

#[test]
fn a_plugin_in_quarantine_or_without_a_place_says_when_to_come_back() {
    let site = site();
    let retry = Duration::from_millis(41_500);
    for (outcome, after) in [
        (EndpointOutcome::Quarantined { retry }, "42"),
        (EndpointOutcome::Busy, "1"),
    ] {
        site.phases.serve(outcome);
        let reply = send(&site, "POST", "small", &[], b"");
        is_the_servers(&reply, 503);
        assert_eq!(reply.header("retry-after"), Some(after));
    }
}

/// FR-019, research R6.
#[test]
fn a_request_waits_for_a_place_for_a_while_and_pages_do_not() {
    let one = Limits {
        endpoint_places: 1,
        endpoint_wait: Duration::from_millis(100),
        ..limits()
    };
    let gate = Gate::default();
    let site = Running::serving(rules(), one, phases(None));
    site.phases.hold_handlers(&gate);
    let mut first = start(&site);
    gate.reached(1);
    let second = send(&site, "POST", "small", &[], b"");
    is_the_servers(&second, 503);
    assert_eq!(second.header("retry-after"), Some("1"));
    assert_eq!(site.get("/").status, 404, "pages have places of their own");
    gate.open();
    assert_eq!(first.answer().unwrap().status, 200);
    assert_eq!(send(&site, "POST", "small", &[], b"").status, 200);
}

/// FR-032: the operator was told at the start.
#[test]
fn an_endpoint_whose_secret_is_missing_is_not_available() {
    let site = Running::serving(rules(), limits(), phases(None));
    let reply = send(&site, "POST", "signed", &[], &vec![b'a'; 60_000]);
    is_the_servers(&reply, 503);
    assert_eq!(reply.header("retry-after"), None);
    assert_eq!(site.phases.driven(), []);
}

/// The headers that sign `message` in this `form` at the second `at`.
fn proof(form: Form, message: &[u8], at: i64) -> Vec<String> {
    let secret = SecretValue::new(SECRET.as_bytes().to_vec()).unwrap();
    let key = ProofKey::new(&ProofKind::Signature(form), &secret).unwrap();
    let moment = Timestamp::from_second(at).unwrap();
    let headers = key.sign(message, "m_1", moment).into_iter();
    headers
        .map(|(name, value)| format!("{name}: {value}"))
        .collect()
}

/// US2 scenarios 1 to 3, FR-030, and FR-031.
#[test]
fn only_a_right_proof_reaches_the_handler_and_all_others_are_told_the_same() {
    let site = site();
    let mut refused = Vec::new();
    let mut ask = |path: &str, headers: &[String], message: &[u8], right: bool| {
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let before = served(&site);
        let reply = send(&site, "POST", path, &headers, message);
        assert_eq!(served(&site) - before, usize::from(right));
        if right {
            assert_eq!((reply.status, reply.text().as_str()), (200, "thanks"));
        } else {
            refused.push(reply);
        }
    };
    let github = proof(Form::Github, b"paid", 0);
    ask("signed", &github, b"paid", true);
    ask("signed", &github, b"paiD", false);
    ask("signed", &[], b"paid", false);
    ask(
        "signed",
        &["X-Hub-Signature-256: sha256=zz".to_owned()],
        b"paid",
        false,
    );
    ask(
        "signed",
        &[github.clone(), github.clone()].concat(),
        b"paid",
        false,
    );
    ask("stripe", &proof(Form::Stripe, b"paid", 0), b"paid", true);
    ask(
        "stripe",
        &proof(Form::Stripe, b"paid", 4_000),
        b"paid",
        false,
    );
    ask("token", &[format!("X-Token: {SECRET}")], b"paid", true);
    ask("token", &["X-Token: other".to_owned()], b"paid", false);
    ask("token", &[], b"", false);
    is_the_servers(&refused[0], 401);
    assert_eq!(refused[0].header("www-authenticate"), Some("Proof"));
    assert_eq!(refused.len(), 7);
    refused.dedup();
    assert_eq!(refused.len(), 1, "{refused:?}");
}

/// What can be refused without the message is refused before any of it came.
#[test]
fn a_message_is_not_awaited_that_would_not_be_believed() {
    let site = site();
    for (path, headers, status) in [
        ("token", &["X-Token: other", "Content-Length: 9"][..], 401),
        ("signed", &["Content-Length: 9"], 401),
        ("small", &["Content-Length: 1025"], 413),
        // The size comes first.
        ("signed", &["Content-Length: 65537"], 413),
    ] {
        let line = format!("POST {PLACE}{path} HTTP/1.1");
        let mut connection = Connection::open(site.address).unwrap();
        let headers = [&[AS_SITE], headers].concat();
        connection.send(&request(&line, &headers)).unwrap();
        let reply = connection.answer().unwrap();
        is_the_servers(&reply, status);
        assert_eq!(reply.header("connection"), Some("close"));
        assert_eq!(connection.rest().unwrap(), b"");
    }
    assert_eq!(site.phases.driven(), []);
}
