//! `endpoint!`, the endpoints of `plugin!`, and what a handler is given and answers
//! (specs/027-plugin-endpoints contracts/sdk.md).

use std::cell::RefCell;

use serde_json::{Value, json};
use whispercms::__private::{Failed, answer, section, section_len};
use whispercms::{
    Answer, ContentType, Endpoint, EndpointHeader, EndpointRequest, Handlers, Host, Level,
    Recorder, Signature,
};

whispercms::endpoint! {
    /// The payment provider says
    /// that an order was paid.
    #[derive(PartialEq)]
    pub OrderPaid = POST "order-paid" at "orders/{number}/paid" {
        headers: ["webhook-id", "X-Kind"],
        largest_message: 16 << 10,
        signature: Stripe("signing"),
    }
}

whispercms::endpoint! { Calendar = GET "calendar" at "events.ics" {} }

whispercms::endpoint! {
    pub(crate) Sync = POST "sync" at "sync" { token: ("X-Token", "sync-1"), largest_message: 7 }
}

fn order_paid(request: &EndpointRequest, host: &impl Host) -> Answer {
    let _ = host.info(request.text().unwrap_or("no text"));
    Answer::json("{}").with_header(EndpointHeader::Vary, "X-Kind")
}

fn calendar(request: &EndpointRequest, _: &impl Host) -> Answer {
    match request.query("page") {
        Some(_) => Answer::redirect("/calendar/"),
        None => Answer::calendar("BEGIN"),
    }
}

fn sync(_: &EndpointRequest, _: &impl Host) -> Answer {
    Answer::status(202)
}

whispercms::plugin! {
    endpoints: [OrderPaid => order_paid, Calendar => calendar, Sync => sync],
}

/// A host that is asked at an endpoint.
struct Asked {
    recorder: Recorder,
    told: Vec<u8>,
    /// `None` when the host does not give it.
    message: Option<Vec<u8>>,
    answers: RefCell<Vec<(String, Vec<u8>)>>,
}

fn copy(data: &[u8], into: &mut [u8]) -> i32 {
    if let Some(room) = into.get_mut(..data.len()) {
        room.copy_from_slice(data);
    }
    i32::try_from(data.len()).unwrap_or(i32::MAX)
}

impl Host for Asked {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.recorder.write(level, text)
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn read_endpoint(&self, into: &mut [u8]) -> i32 {
        copy(&self.told, into)
    }

    fn read_message(&self, into: &mut [u8]) -> i32 {
        let message = self.message.as_ref();
        message.map_or(-1, |message| copy(message, into))
    }

    fn write_answer(&self, head: &[u8], content: &[u8]) -> i32 {
        let head = String::from_utf8_lossy(head).into_owned();
        self.answers.borrow_mut().push((head, content.to_vec()));
        0
    }
}

fn asked(query: &str, message: &[u8]) -> Asked {
    let told = format!(
        r#"{{"endpoint":"calendar","headers":{{"x-kind":"card"}},"message":{},"method":"POST","moment":"2026-12-23T10:00:00Z","path":"/p","query":{query},"segments":{{"number":"17"}}}}"#,
        message.len()
    );
    Asked {
        recorder: Recorder::new(),
        told: told.into_bytes(),
        message: Some(message.to_vec()),
        answers: RefCell::default(),
    }
}

/// What the endpoint numbered `number` answers.
fn run(host: &Asked, number: i32) -> Result<(Value, Vec<u8>), Failed> {
    answer(host, number, 10, &__whispercms_handlers())?;
    let answer = host.answers.borrow_mut().pop();
    let read =
        answer.and_then(|(head, content)| Some((serde_json::from_str(&head).ok()?, content)));
    read.ok_or(Failed)
}

#[test]
fn an_endpoint_has_the_number_of_its_name_among_all() {
    let gave = |number| run(&asked("{}", b"paid"), number);
    assert_eq!(
        gave(0),
        Ok((
            json!({"status": 200, "type": "text/calendar"}),
            b"BEGIN".to_vec()
        ))
    );
    let head = json!({"headers": [["vary", "X-Kind"]], "status": 200, "type": "application/json"});
    assert_eq!(gave(1), Ok((head, b"{}".to_vec())));
    assert_eq!(gave(2), Ok((json!({"status": 202}), Vec::new())));
    let to = run(&asked(r#"{"page":["1","2"]}"#, b""), 0);
    let head = json!({"redirect": "/calendar/", "status": 303});
    assert_eq!(to, Ok((head, Vec::new())));
    let host = asked("{}", b"paid");
    assert!(run(&host, 1).is_ok());
    assert_eq!(host.recorder.lines(), [(Level::Info, "paid".to_owned())]);
}

#[test]
fn a_request_that_cannot_be_answered_is_told_and_fails() {
    let good = asked("{}", b"");
    assert_eq!(run(&good, 3), Err(Failed));
    let line = "endpoint 3 could not be answered: the plugin has no such endpoint";
    assert_eq!(good.recorder.lines(), [(Level::Error, line.to_owned())]);
    let none = answer(&good, 0, 10, &Handlers::NONE);
    assert_eq!(none, Err(Failed));
    let bad = asked("7", b"");
    assert_eq!(run(&bad, 0), Err(Failed));
    let line = "endpoint 0 could not be answered: its request cannot be read";
    assert_eq!(bad.recorder.lines(), [(Level::Error, line.to_owned())]);
    // Without its message, a request is not answered.
    let mut refused = asked("{}", b"paid");
    refused.message = None;
    assert_eq!(run(&refused, 0), Err(Failed));
    // A host without endpoints has no request, and takes no answer.
    let recorder = Recorder::new();
    assert_eq!(
        answer(&recorder, 0, -1, &__whispercms_handlers()),
        Err(Failed)
    );
    assert_eq!(recorder.read_message(&mut []), -1);
    assert_eq!(recorder.write_answer(b"{}", b""), -2);
}

#[test]
fn a_handler_is_given_the_whole_request() {
    let request = EndpointRequest::new()
        .with_segment("number", "17")
        .with_query("q", "a")
        .with_query("q", "b")
        .with_header("X-Kind", "card")
        .with_message([0xff, 0]);
    assert_eq!(request.segment("number"), Some("17"));
    assert_eq!(request.segment("other"), None);
    assert_eq!(request.query("q"), Some("a"));
    assert_eq!(request.queries("q"), ["a", "b"]);
    assert_eq!(request.queries("p"), [""; 0]);
    assert_eq!(request.header("x-kind"), Some("card"));
    assert_eq!(request.header("x-other"), None);
    assert_eq!((request.message(), request.text()), (&[0xff, 0][..], None));
}

#[test]
fn the_section_has_what_the_manifest_says_of_endpoints() {
    const ALL: &[whispercms::__private::DeclaredEndpoint] =
        &[OrderPaid::DECLARED, Calendar::DECLARED, Sync::DECLARED];
    const LENGTH: usize = section_len(&["endpoints"], &[], ALL, &[], &[]);
    let written = section::<LENGTH>(&["endpoints"], &[], std::hint::black_box(ALL), &[], &[]);
    assert_eq!(
        section_len(&[], &[], std::hint::black_box(ALL), &[], &[]),
        LENGTH
    );
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3\n\
         endpoint order-paid\nabout  The payment provider says\nabout  that an order was paid.\n\
         method POST\npath orders/{number}/paid\nheader webhook-id\nheader X-Kind\n\
         largest-message 16384\nsignature stripe\nsecret signing\n\
         endpoint calendar\nmethod GET\npath events.ics\n\
         endpoint sync\nmethod POST\npath sync\nlargest-message 7\ntoken X-Token\nsecret sync-1\n"
    );
    assert_eq!((OrderPaid::NAME, OrderPaid), ("order-paid", OrderPaid));
    let forms = [
        Signature::Github("a"),
        Signature::Forgejo("a"),
        Signature::Stripe("a"),
        Signature::Shopify("a"),
        Signature::Slack("a"),
        Signature::StandardWebhooks("a"),
    ];
    let names = [
        "github",
        "forgejo",
        "stripe",
        "shopify",
        "slack",
        "standard-webhooks",
    ];
    assert_eq!(forms.map(|form| form.parts().0), names);
}

/// Every digit is written, and each rule of a name and a path is checked also while a program runs.
#[test]
fn declarations_are_written_and_checked() {
    use whispercms::__private::{DeclaredEndpoint, check_endpoint, endpoint_number};

    let one = DeclaredEndpoint {
        name: "a",
        method: "POST",
        path: "a",
        ..DeclaredEndpoint::NONE
    };
    let large = DeclaredEndpoint {
        largest_message: Some(987_654),
        ..one
    };
    let larger = DeclaredEndpoint {
        largest_message: Some(103_210),
        ..one
    };
    let [nine, ten] = [9, 10].map(|bytes| DeclaredEndpoint {
        largest_message: Some(bytes),
        ..one
    });
    let length = |endpoint| section_len(&[], &[], &[endpoint], &[], &[]);
    assert_eq!(length(ten), length(nine) + 1);
    assert_eq!(length(large), length(ten) + 4);
    for endpoint in [large, larger, nine, ten] {
        check_endpoint(&endpoint);
        let written = section::<100>(&[], &[], &[endpoint], &[], &[]);
        let text = String::from_utf8_lossy(&written).into_owned();
        let line = format!(
            "largest-message {}\n",
            endpoint.largest_message.unwrap_or(0)
        );
        assert!(text.contains(&line), "{text}");
    }
    let named = |name| DeclaredEndpoint { name, ..one };
    let all = [named("ab"), named("a"), named("b"), named("a-c")];
    let numbers = ["a", "a-c", "ab", "b"].map(|name| endpoint_number(name, &all));
    assert_eq!(numbers, [0, 1, 2, 3]);
    let with = |path| DeclaredEndpoint { path, ..one };
    let secret = |secret| DeclaredEndpoint {
        token: Some(("X-Token", secret)),
        ..one
    };
    let long = "a23456789012345678901234567890123";
    assert_eq!(long.len(), 33);
    check_endpoint(&secret("signing"));
    check_endpoint(&DeclaredEndpoint {
        signature: Some(Signature::Stripe("signing")),
        ..one
    });
    let bad = [
        named(""),
        named("1a"),
        named("a-"),
        named("a_b"),
        named(long),
        with(""),
        with("/a"),
        with("a/"),
        with("a//b"),
        with("a b"),
        with("a?b"),
        secret("Signing"),
    ];
    for (number, bad) in bad.iter().enumerate() {
        let checked = std::panic::catch_unwind(|| check_endpoint(bad));
        assert!(checked.is_err(), "number {number} is not refused");
    }
    assert_eq!(ContentType::Json.as_str(), "application/json");
}
