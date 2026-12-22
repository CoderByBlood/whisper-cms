//! The proposals of plugins as the host gets them, and what it says to them
//! (specs/026-plugin-response-proposals/contracts/sdk.md, host-interface.md).

use std::cell::RefCell;

use serde_json::{Value, json};
use whispercms::theme::Request;
use whispercms::{
    Header, Host, Html, Insert, Level, Link, Meta, Proposal, ProposeError, Recorder, Redirect,
    Refusal, Script, Status,
};

/// Answers every proposal with a number, and keeps which function got what.
struct Numbered(i32, RefCell<Vec<(&'static str, Value)>>);

impl Numbered {
    fn new(number: i32) -> Self {
        Self(number, RefCell::default())
    }

    fn keep(&self, function: &'static str, proposal: &[u8]) -> i32 {
        let read = serde_json::from_slice(proposal).unwrap_or_default();
        self.1.borrow_mut().push((function, read));
        self.0
    }
}

impl Host for Numbered {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn write_proposal(&self, proposal: &[u8]) -> i32 {
        self.keep("response", proposal)
    }

    fn write_script(&self, proposal: &[u8]) -> i32 {
        self.keep("script", proposal)
    }
}

/// A host of before there were proposals.
struct Older;

impl Host for Older {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

#[test]
fn each_kind_is_written_as_the_host_interface_has_it() {
    let host = Numbered::new(0);
    let results = [
        host.propose(Status::GONE),
        host.propose(Redirect::to("/new/")),
        host.propose(Redirect::to("/new/").permanent()),
        host.propose(Header::new("x-robots-tag", "noindex")),
        host.propose(Insert::head_start(Meta::name("description", "Boats"))),
        host.propose(Insert::head_end(Meta::property("og:title", "Boats"))),
        host.propose(Insert::head_end(Link::new(
            "canonical",
            "https://example.com/",
        ))),
        host.propose(Insert::head_end(
            Link::new("alternate", "/de/")
                .hreflang("de")
                .title("Boote")
                .media_type("text/html"),
        )),
        host.propose(Insert::body_start(Html::new("<p>\"Now\"</p>"))),
        host.propose(
            Insert::body_end(Html::new("<p>Closed.</p>"))
                .on_kind("post")
                .on_kind("page")
                .below("/blog/"),
        ),
        host.add_script(Insert::head_end(Script::new("https://a.example/s.js"))),
        host.add_script(
            Insert::body_end(
                Script::new("https://a.example/s.js")
                    .load_async()
                    .integrity("sha384-abc")
                    .data("domain", "example.com"),
            )
            .on_kind("post"),
        ),
        host.add_script(Insert::body_end(
            Script::new("https://a.example/s.js").module(),
        )),
    ];
    assert!(results.iter().all(Result::is_ok));
    let expected = [
        ("response", json!({"status": 410})),
        ("response", json!({"redirect": "/new/", "permanent": false})),
        ("response", json!({"redirect": "/new/", "permanent": true})),
        ("response", json!({"header": ["x-robots-tag", "noindex"]})),
        (
            "response",
            json!({"insert": "head-start", "meta": {"name": "description", "content": "Boats"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "meta": {"property": "og:title", "content": "Boats"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "link": {"rel": "canonical", "href": "https://example.com/"}}),
        ),
        (
            "response",
            json!({"insert": "head-end", "link": {
                "rel": "alternate", "href": "/de/", "hreflang": "de", "title": "Boote",
                "type": "text/html",
            }}),
        ),
        (
            "response",
            json!({"insert": "body-start", "html": "<p>\"Now\"</p>"}),
        ),
        (
            "response",
            json!({"insert": "body-end", "html": "<p>Closed.</p>",
                "when": {"kinds": ["post", "page"], "path": "/blog/"}}),
        ),
        (
            "script",
            json!({"insert": "head-end", "script": "https://a.example/s.js", "load": "defer"}),
        ),
        (
            "script",
            json!({"insert": "body-end", "script": "https://a.example/s.js", "load": "async",
                "integrity": "sha384-abc", "data": {"domain": "example.com"},
                "when": {"kinds": ["post"]}}),
        ),
        (
            "script",
            json!({"insert": "body-end", "script": "https://a.example/s.js", "load": "module"}),
        ),
    ];
    assert_eq!(*host.1.borrow(), expected);
}

#[test]
fn every_status_has_its_number() {
    let statuses = [
        (Status::FORBIDDEN, 403),
        (Status::NOT_FOUND, 404),
        (Status::GONE, 410),
        (Status::UNAVAILABLE_FOR_LEGAL_REASONS, 451),
        (Status::SERVICE_UNAVAILABLE, 503),
        (Status::new(418), 418),
    ];
    for (status, number) in statuses {
        let written = Proposal::from(status).to_string();
        assert_eq!(written, format!("{{\"status\":{number}}}"));
    }
}

#[test]
fn each_result_is_typed_and_says_why() {
    let refused = [
        (1, Refusal::Malformed, "not written as"),
        (2, Refusal::TooMany, "as many as it may"),
        (3, Refusal::TooLarge, "too large"),
        (4, Refusal::TooLate, "made already"),
        (5, Refusal::Status, "this status"),
        (6, Refusal::Address, "another address"),
        (7, Refusal::Header, "this header"),
        (8, Refusal::Value, "one of its values"),
        (9, Refusal::Place, "at this place"),
        (10, Refusal::Entry, "name or relation"),
        (11, Refusal::Markup, "HTML"),
        (12, Refusal::Source, "scripts from this address"),
        (13, Refusal::Other(13), "the number 13"),
        (-3, Refusal::Other(-3), "the number -3"),
    ];
    for (number, refusal, text) in refused {
        let host = Numbered::new(number);
        let error = ProposeError::Refused(refusal);
        assert_eq!(host.propose(Status::GONE), Err(error));
        let script = Insert::body_end(Script::new("https://a.example/s.js"));
        assert_eq!(host.add_script(script), Err(error));
        assert_eq!(refusal.number(), number);
        assert!(error.to_string().contains(text), "{error}");
    }
    for (number, error, text) in [
        (-1, ProposeError::OutOfPhase, "nothing can be proposed here"),
        (-2, ProposeError::Denied, "does not grant"),
    ] {
        assert_eq!(Numbered::new(number).propose(Status::GONE), Err(error));
        assert!(error.to_string().contains(text), "{error}");
    }
}

#[test]
fn a_host_of_before_grants_no_proposal() {
    assert_eq!(Older.propose(Status::GONE), Err(ProposeError::Denied));
    let script = Insert::body_end(Script::new("https://a.example/s.js"));
    assert_eq!(Older.add_script(script), Err(ProposeError::Denied));
}

#[test]
fn a_recorder_keeps_what_was_proposed_in_order() {
    let host = Recorder::new();
    let script = Insert::body_end(Script::new("https://a.example/s.js"));
    assert_eq!(host.propose(Status::GONE), Ok(()));
    assert_eq!(host.add_script(script.clone()), Ok(()));
    let made: [Proposal; 2] = [Status::GONE.into(), script.into()];
    assert_eq!(host.proposals(), made);
}

#[test]
fn a_recorder_refuses_as_it_is_told() {
    for error in [
        ProposeError::Refused(Refusal::TooLate),
        ProposeError::Refused(Refusal::Other(40)),
        ProposeError::Denied,
        ProposeError::OutOfPhase,
    ] {
        let host = Recorder::new().refusing_proposals(error);
        assert_eq!(host.propose(Status::GONE), Err(error));
        let script = Insert::body_end(Script::new("https://a.example/s.js"));
        assert_eq!(host.add_script(script), Err(error));
        assert_eq!(host.proposals(), []);
    }
}

#[test]
fn a_theme_reads_the_status_that_its_page_will_have() {
    let read = |json: &str| serde_json::from_str::<Request>(json).map(|request| request.status());
    assert_eq!(read(r#"{"status": 410}"#).ok(), Some(Some(410)));
    assert_eq!(read("{}").ok(), Some(None));
}
