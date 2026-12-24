//! Contract tests of a call and of what comes of it (specs/028-outbound-network data-model.md
//! `ServiceCall`, `ServiceAnswer`, `CallFailure`, `CallRefusal`, `Outcome`;
//! contracts/{services,host-interface}.md).

use std::time::Duration;

use domain::service::{
    CallFailure, CallRefusal, Outcome, Service, ServiceAnswer, ServiceCall, ServiceHost,
    ServiceMethod, WrittenKey, WrittenService,
};
use proptest::prelude::*;
use serde_json::{Map, Value as Json, json};

const MIB: usize = 1 << 20;

/// The head of a call with `changes` to its fields; `null` takes one away.
fn head(changes: &Json) -> Vec<u8> {
    let usual = json!({ "service": "api.mail.example", "method": "POST", "path": "/v1/send" });
    let all = [&usual, changes].into_iter().filter_map(Json::as_object);
    let mut head: Map<String, Json> = all.flat_map(Clone::clone).collect();
    head.retain(|_, value| !value.is_null());
    Json::Object(head).to_string().into_bytes()
}

fn parse(changes: &Json) -> Result<ServiceCall, CallRefusal> {
    ServiceCall::parse(&head(changes), Vec::new())
}

#[expect(
    clippy::expect_used,
    reason = "a test helper: a failure fails the test"
)]
fn answer(status: u16) -> ServiceAnswer {
    ServiceAnswer::new(status, Vec::new(), Vec::new()).expect("a right answer")
}

#[test]
fn a_call_has_what_the_plugin_says() {
    let text = br#"{"service":"api.mail.example","method":"POST","path":"/v1/send?draft=0","headers":[["Content-Type","application/json"]],"note":"order 17","repeat":true,"seconds":10}"#;
    let call = ServiceCall::parse(text, b"{}".to_vec()).unwrap();
    assert_eq!(call.service().as_str(), "api.mail.example");
    assert_eq!(call.method(), ServiceMethod::Post);
    assert_eq!(call.path(), "/v1/send?draft=0");
    let headers: Vec<_> = call
        .headers()
        .iter()
        .map(|(n, v)| (n.as_str(), v))
        .collect();
    assert_eq!(headers, [("content-type", &"application/json".to_owned())]);
    assert_eq!((call.message(), call.note()), (&b"{}"[..], "order 17"));
    assert_eq!(call.time(), Duration::from_secs(10));
    assert!(call.can_be_repeated());
    assert_eq!(call.held(), 2 + 8);

    let call = parse(&json!({})).unwrap();
    assert!(call.headers().is_empty() && call.message().is_empty() && call.note().is_empty());
    assert_eq!(call.time(), Duration::from_secs(30));
    assert!(!call.can_be_repeated());
}

#[test]
fn a_method_reads_or_can_be_repeated() {
    let all = ServiceMethod::ALL.map(|method| {
        let call = parse(&json!({ "method": method.as_str() })).unwrap();
        let message = ServiceCall::parse(&head(&json!({ "method": method.as_str() })), vec![1]);
        (method.as_str(), call.can_be_repeated(), message.is_ok())
    });
    assert_eq!(
        all,
        [
            ("GET", true, false),
            ("HEAD", true, false),
            ("POST", false, true),
            ("PUT", true, true),
            ("PATCH", false, true),
            ("DELETE", true, true),
        ]
    );
    assert_eq!(ServiceMethod::Patch.to_string(), "PATCH");
}

#[test]
fn what_is_no_call_is_refused() {
    let wrong = [
        json!({ "service": null }),
        json!({ "service": 1 }),
        json!({ "service": "https://api.mail.example" }),
        json!({ "method": null }),
        json!({ "method": "post" }),
        json!({ "method": "CONNECT" }),
        json!({ "method": "TRACE" }),
        json!({ "path": null }),
        json!({ "path": "" }),
        json!({ "path": "v1" }),
        json!({ "path": "https://other.example/" }),
        json!({ "path": "/a b" }),
        json!({ "path": "/a#b" }),
        json!({ "path": "/a\\b" }),
        json!({ "path": "/a\r\nHost: other.example" }),
        json!({ "path": "/é" }),
        json!({ "headers": "a" }),
        json!({ "headers": ["a"] }),
        json!({ "headers": [["a"]] }),
        json!({ "headers": [["a", "b", "c"]] }),
        json!({ "headers": [["a", 1]] }),
        json!({ "headers": [[1, "a"]] }),
        json!({ "headers": [["", "b"]] }),
        json!({ "headers": [["a b", "c"]] }),
        json!({ "headers": [["a:", "c"]] }),
        json!({ "headers": [["a", "b\r\nc: d"]] }),
        json!({ "headers": [["a", "b\u{0}"]] }),
        json!({ "headers": [["a", "é"]] }),
        json!({ "note": 1 }),
        json!({ "repeat": "yes" }),
        json!({ "seconds": 0 }),
        json!({ "seconds": 31 }),
        json!({ "seconds": 1.5 }),
        json!({ "seconds": -1 }),
        json!({ "address": "10.0.0.1" }),
    ];
    for changes in wrong {
        assert_eq!(parse(&changes), Err(CallRefusal::Malformed), "{changes}");
    }
    for text in [&b""[..], b"[]", b"{", b"\xff", b"null"] {
        let refused = ServiceCall::parse(text, Vec::new());
        assert_eq!(refused, Err(CallRefusal::Malformed));
    }
}

#[test]
fn every_limit_of_a_call_holds_from_both_sides() {
    let headers = |count: usize, bytes: usize| {
        let value = "v".repeat(bytes);
        json!({ "headers": vec![["ab", value.as_str()]; count] })
    };
    for (good, bad) in [
        (
            json!({ "path": format!("/{}", "a".repeat(8_191)) }),
            json!({ "path": format!("/{}", "a".repeat(8_192)) }),
        ),
        (
            json!({ "note": "é".repeat(2_048) }),
            json!({ "note": format!("{}a", "é".repeat(2_048)) }),
        ),
        (headers(40, 1), headers(41, 1)),
        (headers(4, 4_094), headers(4, 4_095)),
        (json!({ "seconds": 1 }), json!({ "seconds": 0 })),
        (json!({ "seconds": 30 }), json!({ "seconds": 31 })),
    ] {
        assert!(parse(&good).is_ok());
        assert_eq!(parse(&bad), Err(CallRefusal::Malformed));
    }
    let message = |bytes| ServiceCall::parse(&head(&json!({})), vec![0; bytes]).is_ok();
    assert_eq!((message(MIB), message(MIB + 1)), (true, false));
    // However much of it is escaped, a head that is right is read.
    let escaped = json!({ "note": "\u{1}".repeat(4_096) });
    assert!(parse(&escaped).is_ok());
    let padded = [vec![b' '; 256 << 10], head(&json!({}))].concat();
    assert_eq!(
        ServiceCall::parse(&padded, Vec::new()),
        Err(CallRefusal::Malformed)
    );
}

#[test]
fn a_plugin_cannot_set_what_whispercms_sets() {
    for name in [
        "Host",
        "connection",
        "Keep-Alive",
        "content-length",
        "Transfer-Encoding",
        "TE",
        "trailer",
        "upgrade",
        "expect",
        "HTTP2-Settings",
        "accept-encoding",
        "User-Agent",
        "via",
        "forwarded",
        "x-forwarded-for",
        "X-Forwarded-Whatever",
        "proxy-authorization",
        "Proxy-Whatever",
        "x-real-ip",
    ] {
        let refused = parse(&json!({ "headers": [[name, "a"]] }));
        assert_eq!(refused, Err(CallRefusal::Malformed), "{name}");
    }
    for name in ["Authorization", "Cookie", "Idempotency-Key", "x-forward"] {
        assert!(parse(&json!({ "headers": [[name, "a\tb c"]] })).is_ok());
    }
}

#[test]
fn a_plugin_cannot_set_the_header_of_its_key() {
    let service = |key| {
        let written = WrittenService {
            key,
            ..WrittenService::default()
        };
        Service::read(&written).unwrap()
    };
    let bearer = service(Some(WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    }));
    let header = service(Some(WrittenKey {
        header: Some("X-Api-Key"),
        secret: Some("mail"),
        ..WrittenKey::default()
    }));
    let call = |name| parse(&json!({ "headers": [[name, "a"]] })).unwrap();
    for (service, name, right) in [
        (&bearer, "AUTHORIZATION", false),
        (&bearer, "x-api-key", true),
        (&header, "x-Api-key", false),
        (&header, "authorization", true),
        (&service(None), "authorization", true),
    ] {
        assert_eq!(service.takes(&call(name)), right, "{name}");
    }
}

#[test]
fn an_answer_has_every_status_and_a_limit() {
    let new = ServiceAnswer::new;
    for (status, right) in [
        (199, false),
        (200, true),
        (302, true),
        (599, true),
        (600, false),
    ] {
        let read = new(status, Vec::new(), Vec::new()).map(|answer| answer.status());
        let wanted = right.then_some(status).ok_or(CallFailure::BadAnswer);
        assert_eq!(read, wanted);
    }
    let headers = |count: usize, bytes: usize| {
        let one = ("ab".to_owned(), vec![b'v'; bytes]);
        new(200, vec![one; count], Vec::new()).err()
    };
    assert_eq!(headers(100, 1), None);
    assert_eq!(headers(101, 1), Some(CallFailure::TooLarge));
    assert_eq!(headers(16, 4_094), None);
    assert_eq!(headers(16, 4_095), Some(CallFailure::TooLarge));
    let content = |bytes| new(200, Vec::new(), vec![0; bytes]).err();
    assert_eq!(content(MIB), None);
    assert_eq!(content(MIB + 1), Some(CallFailure::TooLarge));
}

#[test]
fn an_answer_gives_headers_that_are_text() {
    let given = [
        ("Set-Cookie", &b"a=b"[..]),
        ("x-bytes", b"\xff"),
        ("X-Umlaut", "é".as_bytes()),
        ("Content-Encoding", b"Identity"),
    ];
    let given = given.map(|(name, value)| (name.to_owned(), value.to_vec()));
    let answer = ServiceAnswer::new(200, given.to_vec(), b"\xff".to_vec()).unwrap();
    let headers = answer.headers().iter();
    let headers: Vec<_> = headers.map(|(n, v)| (n.as_str(), v.as_str())).collect();
    let wanted = [
        ("set-cookie", "a=b"),
        ("x-umlaut", "é"),
        ("content-encoding", "Identity"),
    ];
    assert_eq!((headers, answer.content()), (wanted.to_vec(), &b"\xff"[..]));
    for compressed in [&b"gzip"[..], b"identity, br", b"\xff"] {
        let header = ("content-encoding".to_owned(), compressed.to_vec());
        let refused = ServiceAnswer::new(200, vec![header], Vec::new());
        assert_eq!(refused, Err(CallFailure::BadAnswer));
    }
}

#[test]
fn a_failure_has_a_name_and_says_whether_to_try_again() {
    let once = parse(&json!({})).unwrap();
    let often = parse(&json!({ "repeat": true })).unwrap();
    let all = CallFailure::ALL.map(|one| {
        assert_eq!(CallFailure::named(one.as_str()), Some(one));
        assert_ne!(one.to_string(), "");
        let repeats = |call| once_or_more(Err(one), call);
        (one.as_str(), repeats(&once), repeats(&often), one.counts())
    });
    assert_eq!(
        all,
        [
            ("not-permitted", false, false, true),
            ("not-found", true, true, true),
            ("no-proxy", true, true, true),
            ("no-connection", true, true, true),
            ("bad-certificate", true, true, true),
            ("timed-out", false, true, true),
            ("broken-off", false, true, true),
            ("too-large", false, false, true),
            ("bad-answer", false, false, true),
            ("gave-key", false, false, true),
            ("no-key", false, false, false),
            ("paused", false, false, false),
        ]
    );
    let unsent = CallFailure::TimedOut { sent: false };
    assert_eq!(unsent.as_str(), "timed-out");
    assert!(once_or_more(Err(unsent), &once));
    assert_eq!(CallFailure::named("other"), None);
}

/// Whether `call` is tried again after `result`.
fn once_or_more(result: Result<ServiceAnswer, CallFailure>, call: &ServiceCall) -> bool {
    Outcome::of(call, result).repeats(call)
}

#[test]
fn some_statuses_are_tried_again_and_others_are_failures() {
    let once = parse(&json!({})).unwrap();
    let often = parse(&json!({ "method": "GET" })).unwrap();
    for (status, repeats, failed) in [
        (200, false, false),
        (302, false, false),
        (429, false, false),
        (499, false, false),
        (500, false, true),
        (502, true, true),
        (503, true, true),
        (504, true, true),
        (505, false, true),
    ] {
        assert_eq!(
            once_or_more(Ok(answer(status)), &often),
            repeats,
            "{status}"
        );
        assert!(!once_or_more(Ok(answer(status)), &once));
        let outcome = Outcome::of(&once, Ok(answer(status)));
        assert_eq!(outcome.failed(), failed, "{status}");
    }
    assert!(Outcome::of(&once, Err(CallFailure::NotFound)).failed());
}

#[test]
fn an_outcome_is_canonical_json() {
    let call = parse(&json!({ "note": "order 17" })).unwrap();
    let headers = vec![("Content-Type".to_owned(), b"application/json".to_vec())];
    let content = br#"{"id":"0123456789abcdefg1"}"#;
    let answer = ServiceAnswer::new(202, headers, content.to_vec()).unwrap();
    let outcome = Outcome::of(&call, Ok(answer));
    assert_eq!(
        outcome.to_json(),
        r#"{"content":27,"headers":[["content-type","application/json"]],"note":"order 17","service":"api.mail.example","status":202}"#
    );
    assert_eq!(outcome.content(), content);
    assert_eq!(
        outcome.service(),
        &ServiceHost::parse("api.mail.example").unwrap()
    );
    assert_eq!(outcome.result().map(ServiceAnswer::status), Ok(202));
    let failed = Outcome::of(&call, Err(CallFailure::TimedOut { sent: true }));
    assert_eq!(
        failed.to_json(),
        r#"{"failure":"timed-out","note":"order 17","service":"api.mail.example"}"#
    );
    assert_eq!(failed.content(), b"");
}

#[test]
fn a_refusal_has_a_code_and_a_name() {
    let all = CallRefusal::ALL.map(|one| {
        assert_ne!(one.to_string(), "");
        (one.code(), one.as_str())
    });
    assert_eq!(
        all,
        [
            (-1, "phase"),
            (-2, "capability"),
            (-3, "malformed"),
            (-4, "service"),
            (-5, "room"),
            (-6, "minute"),
            (-7, "chain"),
            (-8, "time"),
        ]
    );
}

proptest! {
    #[test]
    fn no_accepted_text_can_end_a_line_or_change_the_host(
        path in "(/|//|/\\.\\./|)\\PC{0,20}(\r\n|@|:|#|\\\\| |)\\PC{0,20}",
        name in "[a-zA-Z:\r\n -]{0,12}",
        value in "\\PC{0,10}(\r|\n|\u{0}|\t|)\\PC{0,10}",
    ) {
        let read = parse(&json!({ "path": path, "headers": [[name, value]] }));
        if let Ok(call) = read {
            let line = |text: &str| text.bytes().all(|b| (0x20..0x7f).contains(&b) || b == b'\t');
            prop_assert!(call.path().starts_with('/') && call.path().bytes().all(|b| b.is_ascii_graphic()));
            prop_assert!(!call.path().contains(['#', '\\']));
            prop_assert!(call.headers().iter().all(|(n, v)| line(v) && !n.as_str().contains(':')));
            prop_assert_eq!(call.service().as_str(), "api.mail.example");
        }
    }
}

#[test]
fn the_service_of_a_refused_call_is_told_as_it_was_written() {
    let named = |head: &[u8]| ServiceCall::named_in(head);
    let head = br#"{"service":"http://A.example/","method":7}"#;
    assert_eq!(named(head).as_deref(), Some("http://A.example/"));
    for head in [b"".as_slice(), b"[]", b"{}", br#"{"service":1}"#] {
        assert_eq!(named(head), None);
    }
}
