//! The data of each event, read value for value as the host sends it
//! (specs/024-extension-sdk data-model.md, *Event data*).

use serde_json::{Value, json};
use whispercms::feed::Format;
use whispercms::{
    Change, ContentChange, ContentChanged, ContentResolved, Event, ReadError, RequestHeaders,
    RequestReceived, ResponseAnswering, ResponseHeaders, ResponseSent, SystemStarted,
    SystemStopping,
};

type TestResult = Result<(), ReadError>;

/// The example of docs/guide/extensions.md, *The data of an event*.
const DOCUMENTED: &[u8] = br#"{"method":"GET","path":"/blog/","query":"page=2","feed":null,"headers":{"accept":"text/html","user-agent":"Browser/1.0"},"cut":[]}"#;

fn request() -> Value {
    json!({
        "method": "POST",
        "path": "/a",
        "query": null,
        "headers": {
            "accept": "1", "accept-language": "2", "content-length": "3", "content-type": "4",
            "if-modified-since": "5", "if-none-match": "6", "origin": "7", "referer": "8",
            "user-agent": "9"
        },
        "cut": ["path", "headers.user-agent"]
    })
}

fn answering() -> Value {
    json!({
        "status": 301,
        "headers": {
            "cache-control": "1", "content-length": "2", "content-type": "3", "etag": "4",
            "last-modified": "5", "location": "6"
        },
        "cut": []
    })
}

fn sent() -> Value {
    json!({"status": 200, "bytes": 512, "complete": false, "milliseconds": 7, "cut": []})
}

fn bytes(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

#[test]
fn the_documented_request_is_read_value_for_value() -> TestResult {
    let request = RequestReceived::from_json(DOCUMENTED)?;
    assert_eq!(
        request,
        RequestReceived {
            method: "GET".to_owned(),
            path: "/blog/".to_owned(),
            query: Some("page=2".to_owned()),
            feed: None,
            headers: RequestHeaders {
                accept: Some("text/html".to_owned()),
                user_agent: Some("Browser/1.0".to_owned()),
                ..RequestHeaders::default()
            },
            cut: Vec::new(),
        }
    );
    assert_eq!(request.to_json(), DOCUMENTED);
    Ok(())
}

#[test]
fn every_value_of_every_event_is_read() -> TestResult {
    let request = RequestReceived::from_json(&bytes(&request()))?;
    let numbered = |n: usize| Some(n.to_string());
    assert_eq!(
        request.headers,
        RequestHeaders {
            accept: numbered(1),
            accept_language: numbered(2),
            content_length: numbered(3),
            content_type: numbered(4),
            if_modified_since: numbered(5),
            if_none_match: numbered(6),
            origin: numbered(7),
            referer: numbered(8),
            user_agent: numbered(9),
        }
    );
    assert_eq!((request.method.as_str(), request.query), ("POST", None));
    let content = ContentResolved::from_json(br#"{"kind":"post","address":"/hello/","cut":[]}"#)?;
    assert_eq!(
        (content.kind.as_str(), content.address.as_str()),
        ("post", "/hello/")
    );
    let answer = ResponseAnswering::from_json(&bytes(&answering()))?;
    assert_eq!(answer.status, 301);
    assert_eq!(
        answer.headers,
        ResponseHeaders {
            cache_control: numbered(1),
            content_length: numbered(2),
            content_type: numbered(3),
            etag: numbered(4),
            last_modified: numbered(5),
            location: numbered(6),
        }
    );
    let response = ResponseSent::from_json(&bytes(&sent()))?;
    assert_eq!(
        (
            response.status,
            response.bytes,
            response.complete,
            response.milliseconds
        ),
        (200, 512, false, 7)
    );
    let started = SystemStarted::from_json(br#"{"commit":"abc"}"#)?;
    let stopping = SystemStopping::from_json(br#"{"commit":"def"}"#)?;
    assert_eq!(
        (started.commit.as_str(), stopping.commit.as_str()),
        ("abc", "def")
    );
    assert!(started.cut.is_empty() && stopping.cut.is_empty());
    Ok(())
}

/// A host of before feeds does not say whether it is one.
#[test]
fn an_event_says_which_feed_it_is_about() -> TestResult {
    let of = |feed: &Value| {
        let with = |mut event: Value| {
            event["feed"] = feed.clone();
            bytes(&event)
        };
        let request = RequestReceived::from_json(&with(request()))?.feed;
        let answer = ResponseAnswering::from_json(&with(answering()))?.feed;
        let sent = ResponseSent::from_json(&with(sent()))?.feed;
        assert_eq!((answer, sent), (request, request));
        Ok::<_, ReadError>(request)
    };
    assert_eq!(of(&json!("rss"))?, Some(Format::Rss));
    assert_eq!(of(&json!("atom"))?, Some(Format::Atom));
    assert_eq!(of(&Value::Null)?, None);
    assert_eq!(RequestReceived::from_json(&bytes(&request()))?.feed, None);
    for wrong in [json!("json"), json!(1)] {
        let with = |mut event: Value| {
            event["feed"] = wrong.clone();
            bytes(&event)
        };
        let refused = [
            RequestReceived::from_json(&with(request())).err(),
            ResponseAnswering::from_json(&with(answering())).err(),
            ResponseSent::from_json(&with(sent())).err(),
        ];
        for error in refused {
            let said = error.map_or_else(String::new, |error| error.to_string());
            assert!(
                said.contains("feed is not a format of feeds"),
                "{wrong}: {said}"
            );
        }
    }
    Ok(())
}

#[test]
fn each_event_is_written_as_the_host_sends_it() -> TestResult {
    let answer = ResponseAnswering::from_json(br#"{"status":204,"headers":{},"cut":[]}"#)?;
    assert_eq!(
        answer.to_json(),
        br#"{"status":204,"feed":null,"headers":{},"cut":[]}"#
    );
    let content = ContentResolved::from_json(br#"{"kind":"page","address":"/","cut":[]}"#)?;
    assert_eq!(
        content.to_json(),
        br#"{"kind":"page","address":"/","cut":[]}"#
    );
    let response = ResponseSent::from_json(&bytes(&sent()))?;
    assert_eq!(ResponseSent::from_json(&response.to_json())?, response);
    let started = SystemStarted::from_json(br#"{"commit":"abc"}"#)?;
    assert_eq!(started.to_json(), br#"{"commit":"abc"}"#);
    let stopping = SystemStopping::from_json(br#"{"commit":"abc"}"#)?;
    assert_eq!(stopping.to_json(), br#"{"commit":"abc"}"#);
    Ok(())
}

#[test]
fn what_was_cut_is_named() -> TestResult {
    let request = RequestReceived::from_json(&bytes(&request()))?;
    assert!(request.was_cut("path") && request.was_cut("headers.user-agent"));
    assert!(!request.was_cut("method"));
    let cut = |name: &str| json!(["kind", name]);
    let mut content = json!({"kind": "post", "address": "/", "cut": cut("address")});
    assert!(ContentResolved::from_json(&bytes(&content))?.was_cut("address"));
    content["cut"] = json!([]);
    assert!(!ContentResolved::from_json(&bytes(&content))?.was_cut("address"));
    let mut answer = answering();
    answer["cut"] = json!(["headers.location"]);
    assert!(ResponseAnswering::from_json(&bytes(&answer))?.was_cut("headers.location"));
    let mut response = sent();
    response["cut"] = json!(["status"]);
    assert!(ResponseSent::from_json(&bytes(&response))?.was_cut("status"));
    let started = SystemStarted::from_json(br#"{"commit":"a","cut":["commit"]}"#)?;
    let stopping = SystemStopping::from_json(br#"{"commit":"a","cut":["commit"]}"#)?;
    assert!(started.was_cut("commit") && stopping.was_cut("commit"));
    Ok(())
}

#[test]
fn values_that_this_version_does_not_know_are_ignored() -> TestResult {
    let mut data = request();
    data["later"] = json!({"nested": [1, 2]});
    data["headers"]["x-later"] = json!(5);
    let request = RequestReceived::from_json(&bytes(&data))?;
    assert_eq!(request.path, "/a");
    Ok(())
}

/// The reason that reading `data` as `E` gives, or what it gave instead.
fn reason<E: Event + std::fmt::Debug>(data: &Value) -> String {
    match E::from_json(&bytes(data)) {
        Err(ReadError::Malformed { reason }) => reason,
        other => format!("not malformed: {other:?}"),
    }
}

/// `value` with `new` at `path`.
fn set(value: &Value, path: &[&str], new: Value) -> Value {
    let mut changed = value.clone();
    let mut at = Some(&mut changed);
    for key in path {
        at = at.and_then(|inner| inner.get_mut(*key));
    }
    if let Some(slot) = at {
        *slot = new;
    }
    changed
}

/// How a test reads data as one event.
type Reader = fn(&Value) -> String;

/// Every way of breaking `valid`: each value missing, and each of another type, with the reason.
fn broken(valid: &Value) -> Vec<(Value, String)> {
    let mut all = Vec::new();
    let Some(object) = valid.as_object() else {
        return all;
    };
    for (name, value) in object {
        if name == "cut" {
            continue;
        }
        let mut missing = valid.clone();
        if let Some(map) = missing.as_object_mut() {
            map.remove(name);
        }
        all.push((missing, format!("{name} is missing")));
        let other = if value.is_string() || value.is_null() {
            json!(1)
        } else {
            json!("x")
        };
        let mistyped = set(valid, &[name], other);
        let what = match value {
            Value::String(_) | Value::Null => "is not text",
            Value::Bool(_) => "is not true or false",
            Value::Object(_) => "is not an object",
            _ => "is not a whole number of 0 or more",
        };
        all.push((mistyped, format!("{name} {what}")));
        if let Value::Object(headers) = value {
            for header in headers.keys() {
                let mistyped = set(valid, &[name, header], json!(1));
                all.push((mistyped, format!("headers.{header} is not text")));
            }
        }
    }
    let mut cut = valid.clone();
    if let Some(map) = cut.as_object_mut() {
        map.insert("cut".to_owned(), json!(["a", 1]));
    }
    all.push((cut, "cut is not a list of names".to_owned()));
    all
}

#[test]
fn a_missing_or_mistyped_value_is_named() {
    let commit = json!({"commit": "abc"});
    let content = json!({"kind": "post", "address": "/", "cut": []});
    let checks: [(Value, Reader); 6] = [
        (request(), reason::<RequestReceived>),
        (content, reason::<ContentResolved>),
        (answering(), reason::<ResponseAnswering>),
        (sent(), reason::<ResponseSent>),
        (commit.clone(), reason::<SystemStarted>),
        (commit, reason::<SystemStopping>),
    ];
    for (valid, read) in checks {
        for (data, expected) in broken(&valid) {
            assert_eq!(read(&data), expected, "{data}");
        }
        assert_eq!(read(&json!([valid])), "the data is not a JSON object");
    }
    let mut big = sent();
    big["status"] = json!(65_536);
    assert_eq!(reason::<ResponseSent>(&big), "status is more than 65535");
    let mut cut = request();
    cut["cut"] = json!("path");
    assert_eq!(
        reason::<RequestReceived>(&cut),
        "cut is not a list of names"
    );
    assert_eq!(
        RequestReceived::from_json(b"{"),
        Err(ReadError::Malformed {
            reason: "the data is not a JSON object".to_owned()
        })
    );
}

/// specs/039-live-content-updates contracts/host-interface.md.
#[test]
fn changed_content_is_read_as_the_host_sends_it() -> Result<(), ReadError> {
    let data = br#"{"changes":[{"change":"published","kind":"post","address":"/a/"},{"change":"changed","kind":"page","address":"/b/","former":"/c/"},{"change":"removed","kind":"recipes","address":"/recipes/d/"}],"part":2,"parts":3}"#;
    let event = ContentChanged::from_json(data)?;
    let of = |change, kind: &str, address: &str, former: Option<&str>| ContentChange {
        change,
        kind: kind.to_owned(),
        address: address.to_owned(),
        former: former.map(str::to_owned),
    };
    let changes = vec![
        of(Change::Published, "post", "/a/", None),
        of(Change::Changed, "page", "/b/", Some("/c/")),
        of(Change::Removed, "recipes", "/recipes/d/", None),
    ];
    let expected = ContentChanged {
        changes,
        part: 2,
        parts: 3,
    };
    assert_eq!(event, expected);
    assert_eq!(event.to_json(), data);
    assert!(ContentChanged::from_json(b"{").is_err());
    for (data, why) in [
        (json!({}), "changes is missing"),
        (json!({"changes": 1}), "changes is not a list"),
        (json!({"changes": [1]}), "changes has what is not an object"),
        (json!({"changes": [{}]}), "change is missing"),
        (
            json!({"changes": [{"change": "moved"}]}),
            "change is not what can become of an item",
        ),
        (
            json!({"changes": [{"change": "removed"}]}),
            "kind is missing",
        ),
        (
            json!({"changes": [{"change": "removed", "kind": "post"}]}),
            "address is missing",
        ),
        (
            json!({"changes": [{"change": "changed", "kind": "post", "address": "/", "former": 1}]}),
            "former is not text",
        ),
        (
            json!({"changes": [], "part": -1}),
            "part is not a whole number of 0 or more",
        ),
        (json!({"changes": [], "part": 1}), "parts is missing"),
    ] {
        assert_eq!(reason::<ContentChanged>(&data), why, "{data}");
    }
    Ok(())
}

#[test]
fn each_event_has_its_name_and_number() {
    let all = [
        (RequestReceived::NAME, RequestReceived::NUMBER),
        (ContentResolved::NAME, ContentResolved::NUMBER),
        (ResponseAnswering::NAME, ResponseAnswering::NUMBER),
        (ResponseSent::NAME, ResponseSent::NUMBER),
        (SystemStarted::NAME, SystemStarted::NUMBER),
        (SystemStopping::NAME, SystemStopping::NUMBER),
        (ContentChanged::NAME, ContentChanged::NUMBER),
    ];
    assert_eq!(
        all,
        [
            ("request.received", 1),
            ("content.resolved", 2),
            ("response.answering", 3),
            ("response.sent", 4),
            ("system.started", 5),
            ("system.stopping", 6),
            ("content.changed", 10),
        ]
    );
}

#[test]
fn an_example_request_is_a_get_of_its_path() {
    assert_eq!(
        RequestReceived::example("/hello"),
        RequestReceived {
            method: "GET".to_owned(),
            path: "/hello".to_owned(),
            query: None,
            feed: None,
            headers: RequestHeaders::default(),
            cut: Vec::new(),
        }
    );
}
