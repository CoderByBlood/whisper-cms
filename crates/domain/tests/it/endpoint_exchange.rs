//! Contract tests of what the handler of an endpoint gets and answers (specs/027-plugin-endpoints
//! data-model.md `EndpointRequest`, `EndpointAnswer`; contracts/host-interface.md, contracts/http.md).

use std::collections::BTreeMap;

use domain::configuration::BaseAddress;
use domain::endpoint::{
    ContentType, ENDPOINT_HEADERS, Endpoint, EndpointAnswer, EndpointAnswerLimits,
    EndpointAnswerProblem, EndpointHeader, EndpointName, EndpointRequest, Sent, WrittenEndpoint,
};
use domain::theme::HeaderProblem;
use jiff::Timestamp;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

fn parse(head: &Json, content: &[u8]) -> Result<Sent, EndpointAnswerProblem> {
    let base = BaseAddress::parse("https://example.com/blog/");
    let base = base.or(Err(EndpointAnswerProblem::Elsewhere))?;
    EndpointAnswer::parse(head.to_string().as_bytes(), content.to_vec(), &base)
        .map(|answer| answer.sent(false))
}

fn header<'a>(sent: &'a Sent, name: &str) -> Vec<&'a str> {
    let found = sent.headers.iter().filter(|(one, _)| *one == name);
    found.map(|(_, value)| value.as_str()).collect()
}

fn asked(query: Option<&str>, headers: &[(&str, &[u8])]) -> Option<Json> {
    let written = WrittenEndpoint {
        method: Some("POST"),
        path: Some("orders/{number}/paid"),
        headers: vec!["webhook-id", "content-type", "x-more"],
        ..WrittenEndpoint::default()
    };
    let request = EndpointRequest {
        name: &EndpointName::new("order-paid").ok()?,
        endpoint: &Endpoint::read(&written).ok()?,
        path: "/_whisper/plugins/acme/shop/orders/1%207/paid",
        segments: &BTreeMap::from([("number".to_owned(), "1 7".to_owned())]),
        query,
        headers,
        moment: "2026-12-23T10:00:00Z"
            .parse()
            .unwrap_or(Timestamp::UNIX_EPOCH),
        message: 10_240,
    };
    serde_json::from_str(&request.to_json()).ok()
}

#[test]
fn a_handler_gets_what_was_asked_and_the_headers_that_it_declares() {
    let request = asked(
        Some("q=a+b&q=%C3%A9&x=%FF&flag"),
        &[
            ("Webhook-Id", b"m_1"),
            ("X-More", b"a"),
            ("Cookie", b"secret"),
            ("x-more", b"\xff"),
        ],
    );
    let expected = json!({
        "endpoint": "order-paid",
        "headers": {"webhook-id": "m_1", "x-more": "a, \u{fffd}"},
        "message": 10240,
        "method": "POST",
        "moment": "2026-12-23T10:00:00Z",
        "path": "/_whisper/plugins/acme/shop/orders/1%207/paid",
        "query": {"q": ["a b", "é"], "x": ["\u{fffd}"], "flag": [""]},
        "segments": {"number": "1 7"},
    });
    assert_eq!(request, Some(expected));
    let least = asked(None, &[]).unwrap();
    assert_eq!(
        (&least["query"], &least["headers"]),
        (&json!({}), &json!({}))
    );
    let long = "a".repeat(100_000);
    let whole = asked(Some(&format!("q={long}")), &[]).unwrap();
    assert_eq!(whole["query"]["q"][0].as_str(), Some(long.as_str()));
}

#[test]
fn every_status_of_the_list_may_be_answered_and_no_other() {
    let with_content = [200, 201, 202, 400, 403, 404, 409, 410, 422, 429, 503];
    for status in 0..1_000 {
        let empty = parse(&json!({"status": status}), b"");
        let content = parse(&json!({"status": status, "type": "text/plain"}), b"text");
        let redirect = parse(&json!({"status": status, "redirect": "/blog/"}), b"");
        assert_eq!(
            empty.is_ok(),
            with_content.contains(&status) || status == 204,
            "{status}"
        );
        assert_eq!(content.is_ok(), with_content.contains(&status), "{status}");
        assert_eq!(
            redirect.is_ok(),
            [301, 302, 303].contains(&status),
            "{status}"
        );
        for sent in [empty, content, redirect].into_iter().flatten() {
            assert_eq!(sent.status, status);
        }
    }
    assert_eq!(parse(&json!({}), b"").unwrap().status, 200);
    let refused = Err(EndpointAnswerProblem::NoContent);
    assert_eq!(parse(&json!({"status": 204}), b"x"), refused);
    assert_eq!(
        parse(&json!({"status": 204, "type": "text/plain"}), b""),
        refused
    );
    assert_eq!(parse(&json!({"redirect": "/blog/"}), b"x"), refused);
    assert_eq!(
        parse(&json!({"redirect": "/blog/", "type": "text/plain"}), b""),
        refused
    );
    assert_eq!(
        parse(&json!({"status": 200}), b"x"),
        Err(EndpointAnswerProblem::NoType)
    );
}

#[test]
fn every_type_is_sent_as_it_is_and_text_is_utf_8() {
    let text = [
        "text/plain",
        "text/csv",
        "text/calendar",
        "application/json",
        "application/problem+json",
        "application/feed+json",
        "application/rss+xml",
        "application/atom+xml",
        "image/svg+xml",
    ];
    let bytes = [
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/avif",
    ];
    let all: Vec<_> = text.into_iter().chain(bytes).collect();
    assert_eq!(ContentType::ALL.map(|one| one.to_string()).to_vec(), all);
    for name in text {
        let sent = parse(&json!({"type": name}), "é".as_bytes()).unwrap();
        assert_eq!(
            header(&sent, "content-type"),
            [format!("{name}; charset=utf-8")]
        );
        assert_eq!(sent.content, "é".as_bytes());
        let not_text = parse(&json!({"type": name}), b"\xff");
        assert_eq!(not_text, Err(EndpointAnswerProblem::NotText), "{name}");
    }
    for name in bytes {
        let sent = parse(&json!({"type": name}), b"\xff").unwrap();
        assert_eq!(header(&sent, "content-type"), [name]);
    }
    for name in [
        "text/html",
        "application/xhtml+xml",
        "text/xml",
        "text/javascript",
        "Text/Plain",
        "text/plain; charset=x",
    ] {
        let refused = parse(&json!({"type": name}), b"");
        let is_type = matches!(
            refused,
            Err(EndpointAnswerProblem::Field { field: "type", .. })
        );
        assert!(is_type, "{name}");
    }
}

#[test]
fn an_answer_has_the_headers_that_protect_it_whatever_the_plugin_sets() {
    let sent = parse(&json!({"status": 202}), b"").unwrap();
    assert_eq!(header(&sent, "cache-control"), ["no-store"]);
    for (name, value) in ENDPOINT_HEADERS {
        assert_eq!(header(&sent, name), [value]);
    }
    assert!(header(&sent, "content-type").is_empty() && sent.content.is_empty());
    let head = json!({"headers": [
        ["Cache-Control", "public, max-age=60"], ["Content-Language", "en"], ["Retry-After", "5"],
        ["Vary", "Accept"], ["X-Robots-Tag", "noindex"],
    ]});
    let sent = parse(&head, b"").unwrap();
    assert_eq!(header(&sent, "cache-control"), ["public, max-age=60"]);
    assert_eq!(
        (header(&sent, "vary"), header(&sent, "x-robots-tag")),
        (vec!["Accept"], vec!["noindex"])
    );
    assert_eq!(sent.headers.len(), 5 + ENDPOINT_HEADERS.len());
    // After a proof, no cache may keep it.
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let answer = EndpointAnswer::parse(head.to_string().as_bytes(), Vec::new(), &base).unwrap();
    assert_eq!(answer.status(), 200);
    assert_eq!(header(&answer.sent(true), "cache-control"), ["no-store"]);
}

#[test]
fn other_headers_and_values_are_refused_at_their_place() {
    let refused = |headers: Json| parse(&json!({"headers": headers}), b"");
    for (header, problem) in [
        (["Set-Cookie", "a=b"], HeaderProblem::Name),
        (["Location", "/"], HeaderProblem::Name),
        (["Content-Security-Policy", "none"], HeaderProblem::Name),
        (["Access-Control-Allow-Origin", "*"], HeaderProblem::Name),
        (["Vary", ""], HeaderProblem::Value),
        (["Vary", "a\nb"], HeaderProblem::Value),
        (["Cache-Control", "forever"], HeaderProblem::Directive),
        (["VARY", "Accept"], HeaderProblem::Repeated),
    ] {
        let found = refused(json!([["Vary", "Origin"], header]));
        assert_eq!(
            found,
            Err(EndpointAnswerProblem::Header {
                position: 2,
                problem
            }),
            "{header:?}"
        );
    }
    for headers in [
        json!({}),
        json!(["Vary"]),
        json!([["Vary"]]),
        json!([["Vary", 1]]),
    ] {
        let found = refused(headers);
        assert!(matches!(
            found,
            Err(EndpointAnswerProblem::Field {
                field: "headers",
                ..
            })
        ));
    }
    let header = EndpointHeader::new("Retry-After", "10").unwrap();
    assert_eq!((header.name(), header.value()), ("retry-after", "10"));
}

#[test]
fn a_redirect_stays_below_the_base_address() {
    let sent = parse(&json!({"redirect": "/blog/thanks/?order=17"}), b"").unwrap();
    assert_eq!(
        (sent.status, header(&sent, "location")),
        (303, vec!["/blog/thanks/?order=17"])
    );
    for to in ["/", "/other/", "/blog/../"] {
        let found = parse(&json!({"redirect": to}), b"");
        assert_eq!(found, Err(EndpointAnswerProblem::Elsewhere), "{to}");
    }
    for to in [
        json!("//example.org/"),
        json!("https://example.org/"),
        json!("/\\example.org/"),
        json!("/a b"),
        json!(""),
        json!(1),
    ] {
        let found = parse(&json!({"redirect": to}), b"");
        assert!(
            matches!(
                found,
                Err(EndpointAnswerProblem::Field {
                    field: "redirect",
                    ..
                })
            ),
            "{to}"
        );
    }
}

#[test]
fn an_answer_that_is_too_large_or_is_none_is_refused() {
    let content = vec![b'a'; EndpointAnswerLimits::CONTENT + 1];
    let text = json!({"type": "text/plain"});
    assert!(parse(&text, &content[1..]).is_ok());
    assert_eq!(
        parse(&text, &content),
        Err(EndpointAnswerProblem::ContentTooLarge)
    );
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let head = |bytes: usize| {
        EndpointAnswer::parse(
            format!("{{}}{}", " ".repeat(bytes - 2)).as_bytes(),
            Vec::new(),
            &base,
        )
    };
    assert!(head(EndpointAnswerLimits::HEAD).is_ok());
    assert_eq!(
        head(EndpointAnswerLimits::HEAD + 1),
        Err(EndpointAnswerProblem::HeadTooLarge)
    );
    for bad in ["", "[]", "{", "\u{0}"] {
        let found = EndpointAnswer::parse(bad.as_bytes(), Vec::new(), &base);
        assert_eq!(found, Err(EndpointAnswerProblem::NotJson), "{bad}");
    }
    assert_eq!(
        parse(&json!({"cookies": []}), b""),
        Err(EndpointAnswerProblem::UnknownField)
    );
}

#[test]
fn no_problem_shows_anything_of_the_answer() {
    let mark = "z7z7z7";
    for (head, content) in [
        (json!({mark: 1}), ""),
        (json!({"status": mark}), ""),
        (json!({"type": mark}), ""),
        (json!({"redirect": mark}), ""),
        (json!({"redirect": format!("/{mark}")}), ""),
        (json!({"headers": [[mark, "a"]]}), ""),
        (json!({"headers": [["cache-control", mark]]}), ""),
        (json!({}), mark),
        (json!({"status": 204}), mark),
    ] {
        let problem = parse(&head, content.as_bytes()).unwrap_err();
        assert!(!problem.to_string().contains(mark) && !format!("{problem:?}").contains(mark));
    }
    assert_eq!(
        EndpointAnswerProblem::Missing.to_string(),
        "the handler gave no answer"
    );
}

proptest! {
    #[test]
    fn any_bytes_are_an_answer_or_a_problem(head in prop::collection::vec(any::<u8>(), 0..100)) {
        let base = BaseAddress::parse("https://example.com/").unwrap();
        let _ = EndpointAnswer::parse(&head, Vec::new(), &base);
    }
}
