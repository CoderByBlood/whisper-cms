//! `service!`, the services of `plugin!`, and what a handler asks of them and is told
//! (specs/028-outbound-network contracts/sdk.md).

use std::hint::black_box;
use std::panic::catch_unwind;

use serde_json::{Value, json};
use whispercms::__private::{
    DeclaredService, Failed, check_service, check_services, outcome, section, section_len,
};
use whispercms::{
    CallFailure, CallRefusal, Handlers, Host, Level, Outcome, Recorder, Service, ServiceAnswer,
    ServiceRequest, WaitError,
};

whispercms::service! {
    /// Sends the confirmation
    /// of an order.
    #[derive(PartialEq)]
    pub Mail = "api.mail.example" { bearer: "mail" }
}

whispercms::service! {
    pub(crate) Payments = "pay.example:8443" { header: ("X-Api-Key", "payments"), wait: true }
}

whispercms::service! { Printer = "[::1]:631" { wait: false, user: ("shop-keeper", "printer") } }

whispercms::service! { Spam = "spam.example" {} }

fn answered(outcome: &Outcome, host: &impl Host) {
    let what = match outcome.result() {
        Ok(answer) => format!("{} {:?}", answer.status(), answer.text()),
        Err(failure) => failure.to_string(),
    };
    let from = outcome.is_from(&Mail);
    let _ = host.info(&format!("{from} {} {what}", outcome.note()));
}

whispercms::plugin! { services: [Mail, Payments, Printer, Spam] => answered }

/// A host that says `number` to each call, and tells of what came of one.
struct Telling {
    recorder: Recorder,
    number: i32,
    told: Option<Vec<u8>>,
    content: Option<Vec<u8>>,
}

impl Telling {
    fn new(told: &Value, content: Option<&[u8]>) -> Self {
        Self {
            recorder: Recorder::new(),
            number: 0,
            told: Some(told.to_string().into_bytes()),
            content: content.map(<[u8]>::to_vec),
        }
    }
}

fn copy(data: Option<&Vec<u8>>, into: &mut [u8]) -> i32 {
    data.map_or(-1, |data| {
        if let Some(room) = into.get_mut(..data.len()) {
            room.copy_from_slice(data);
        }
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    })
}

impl Host for Telling {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.recorder.write(level, text)
    }

    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }

    fn write_call(&self, _: &[u8], _: &[u8]) -> i32 {
        self.number
    }

    fn write_wait(&self, _: &[u8], _: &[u8]) -> i32 {
        self.number
    }

    fn read_outcome(&self, into: &mut [u8]) -> i32 {
        copy(self.told.as_ref(), into)
    }

    fn read_content(&self, into: &mut [u8]) -> i32 {
        copy(self.content.as_ref(), into)
    }
}

/// A host of an older interface.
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
fn every_method_has_a_constructor() {
    let all = [
        ServiceRequest::get("/a?b=c"),
        ServiceRequest::head("/a?b=c"),
        ServiceRequest::post("/a?b=c"),
        ServiceRequest::put("/a?b=c"),
        ServiceRequest::patch("/a?b=c"),
        ServiceRequest::delete("/a?b=c"),
    ];
    let host = Recorder::new();
    for request in &all {
        assert_eq!(host.call(&Mail, request.clone()), Ok(()));
        assert_eq!(request.path, "/a?b=c");
    }
    let methods = all.each_ref().map(|request| request.method);
    assert_eq!(methods, ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"]);
    let calls = host.calls();
    let given: Vec<_> = calls.iter().map(|call| &call.request).collect();
    assert_eq!(given, all.each_ref(), "each arrives as it was made");
    let to = |call: &whispercms::RecordedCall| call.service == "api.mail.example" && !call.waited;
    assert!(calls.iter().all(to));
}

#[test]
fn a_request_has_what_was_added() {
    let request = ServiceRequest::post("/")
        .header("X-Kind", "order")
        .json(r#"{"a":1}"#)
        .note("order 17")
        .repeat()
        .seconds(10);
    let kind = |kind: &str| ("Content-Type".to_owned(), kind.to_owned());
    let headers = [
        ("X-Kind".to_owned(), "order".to_owned()),
        kind("application/json"),
    ];
    assert_eq!(
        (&request.headers[..], &request.message[..]),
        (&headers[..], &br#"{"a":1}"#[..])
    );
    assert_eq!(
        (request.note.as_str(), request.repeat, request.seconds),
        ("order 17", true, Some(10))
    );
    let host = Recorder::new();
    assert_eq!(host.call(&Payments, request.clone()), Ok(()));
    assert_eq!(host.calls()[0].request, request);

    let text = ServiceRequest::put("/").text("Grüße");
    assert_eq!(text.headers, [kind("text/plain; charset=utf-8")]);
    assert_eq!(text.message, "Grüße".as_bytes());
    let form =
        ServiceRequest::post("/").form([("a b", "ü&=/~"), ("empty", ""), ("safe", "aZ09*-._")]);
    assert_eq!(form.headers, [kind("application/x-www-form-urlencoded")]);
    assert_eq!(form.message, b"a+b=%C3%BC%26%3D%2F%7E&empty=&safe=aZ09*-._");
    let bytes = ServiceRequest::post("/").bytes([0xff, 0]);
    assert_eq!(
        (&bytes.message[..], bytes.headers.len()),
        (&[0xff, 0][..], 0)
    );
}

#[test]
fn each_refusal_is_typed_and_named() {
    let names = [
        "phase",
        "capability",
        "malformed",
        "service",
        "room",
        "minute",
        "chain",
        "time",
    ];
    assert_eq!(CallRefusal::ALL.map(CallRefusal::name), names);
    assert_eq!(
        CallRefusal::ALL.map(CallRefusal::number),
        [-1, -2, -3, -4, -5, -6, -7, -8]
    );
    let mut texts: Vec<_> = CallRefusal::ALL.iter().map(ToString::to_string).collect();
    texts.push(CallRefusal::Other(-9).to_string());
    assert_eq!(texts[8], "the host's reason has the number -9");
    texts.sort_unstable();
    texts.dedup();
    assert_eq!(texts.len(), 9, "each has words of its own");
    assert_eq!(CallRefusal::Other(-9).name(), "other");
    let mut host = Telling::new(&json!({}), None);
    for refusal in [&CallRefusal::ALL[..], &[CallRefusal::Other(-9)]].concat() {
        host.number = refusal.number();
        assert_eq!(host.call(&Spam, ServiceRequest::get("/")), Err(refusal));
        let waited = host.wait(&Payments, ServiceRequest::get("/"));
        assert_eq!(waited, Err(WaitError::Refused(refusal)));
        let recorder = Recorder::new().refusing_calls(refusal);
        assert_eq!(recorder.call(&Spam, ServiceRequest::get("/")), Err(refusal));
        let waited = recorder.wait(&Payments, ServiceRequest::get("/"));
        assert_eq!(
            (waited, recorder.calls().len()),
            (Err(WaitError::Refused(refusal)), 0)
        );
    }
    assert_eq!(
        Older.call(&Spam, ServiceRequest::get("/")),
        Err(CallRefusal::Capability)
    );
    let waited = Older.wait(&Payments, ServiceRequest::get("/"));
    assert_eq!(waited, Err(WaitError::Refused(CallRefusal::Capability)));
    assert_eq!(
        (Older.read_outcome(&mut []), Older.read_content(&mut [])),
        (-1, -1)
    );
}

#[test]
fn an_error_of_a_wait_says_what_went_wrong() {
    let late = WaitError::Failed(CallFailure::TimedOut);
    assert_eq!(late.to_string(), "the service did not answer: timed-out");
    let refused = WaitError::Refused(CallRefusal::Time).to_string();
    let expected = format!("the call is refused: {}", CallRefusal::Time);
    assert_eq!(refused, expected);
}

#[test]
fn each_failure_is_typed_and_named() {
    let names = [
        "not-permitted",
        "not-found",
        "no-proxy",
        "no-connection",
        "bad-certificate",
        "timed-out",
        "broken-off",
        "too-large",
        "bad-answer",
        "gave-key",
        "no-key",
        "paused",
    ];
    assert_eq!(CallFailure::ALL.map(CallFailure::name), names);
    for name in names {
        let told = json!({"failure": name, "note": "", "service": "pay.example:8443"});
        let waited = Telling::new(&told, None).wait(&Payments, ServiceRequest::get("/"));
        assert_eq!(waited, Err(WaitError::Failed(CallFailure::named(name))));
        assert_eq!(CallFailure::named(name).to_string(), name);
    }
    assert_eq!(CallFailure::named("new"), CallFailure::Other);
    assert_eq!(CallFailure::Other.to_string(), "other");
}

#[test]
fn a_handler_waits_for_answers_in_order() {
    let first = ServiceAnswer::new(200)
        .with_header("X-A", "b")
        .with_content("paid");
    let host = Recorder::new()
        .with_answer(&Payments, Ok(first.clone()))
        .with_answer(&Payments, Err(CallFailure::TimedOut));
    let ask = || host.wait(&Payments, ServiceRequest::get("/orders/17"));
    assert_eq!(ask(), Ok(first));
    assert_eq!(ask(), Err(WaitError::Failed(CallFailure::TimedOut)));
    assert_eq!(ask(), Err(WaitError::Failed(CallFailure::NoConnection)));
    assert!(host.calls().iter().all(|call| call.waited));
    // What a host tells that is no outcome is none.
    let odd = Telling::new(&json!({"note": "", "service": "pay.example:8443"}), None);
    let waited = odd.wait(&Payments, ServiceRequest::get("/"));
    assert_eq!(waited, Err(WaitError::Failed(CallFailure::Other)));
}

#[test]
fn an_answer_is_read_as_it_came() {
    let answer = ServiceAnswer::new(202)
        .with_header("Set-Cookie", "a=1")
        .with_header("set-cookie", "b=2")
        .with_content([0xff]);
    assert_eq!(answer.header("SET-COOKIE"), Some("a=1"));
    assert_eq!(answer.header("x-other"), None);
    assert_eq!((answer.content(), answer.text()), (&[0xff][..], None));
}

#[test]
fn the_handler_of_services_is_told_what_came_of_a_call() {
    let told = json!({
        "content": 4, "headers": [["x-a", "b"]], "note": "17", "service": "api.mail.example", "status": 202,
    });
    let host = Telling::new(&told, Some(b"sent"));
    assert_eq!(outcome(&host, 0, 10, &__whispercms_handlers()), Ok(()));
    let line = "true 17 202 Some(\"sent\")";
    assert_eq!(host.recorder.lines(), [(Level::Info, line.to_owned())]);
    let told = json!({"failure": "timed-out", "note": "", "service": "spam.example"});
    let host = Telling::new(&told, None);
    assert_eq!(outcome(&host, 3, 10_000, &__whispercms_handlers()), Ok(()));
    assert_eq!(
        host.recorder.lines(),
        [(Level::Info, "false  timed-out".to_owned())]
    );
    assert_eq!(
        outcome(&host, 3, 10, &Handlers::NONE),
        Ok(()),
        "nothing handles it"
    );
    // An outcome that cannot be read is told of, and fails.
    let answer =
        json!({"content": 4, "headers": [], "note": "", "service": "a.example", "status": 200});
    for (told, number) in [(json!(7), 1), (answer, 2)] {
        let host = Telling::new(&told, None);
        assert_eq!(
            outcome(&host, number, -1, &__whispercms_handlers()),
            Err(Failed)
        );
        let line = format!("what came of a call to service {number} could not be read");
        assert_eq!(host.recorder.lines(), [(Level::Error, line)]);
    }
    assert_eq!(
        outcome(&Recorder::new(), 0, 0, &__whispercms_handlers()),
        Err(Failed)
    );
    let made = Outcome::new(&Spam, "a", Ok(ServiceAnswer::new(200)));
    assert_eq!(
        (made.service(), made.is_from(&Spam), made.is_from(&Mail)),
        ("spam.example", true, false)
    );
}

#[test]
fn a_recorder_takes_only_calls() {
    let host = Recorder::new();
    for head in [
        &b"7"[..],
        br#"{"service":"a.example","method":"BREW","path":"/"}"#,
    ] {
        assert_eq!(host.write_call(head, b""), -3);
        assert_eq!(host.write_wait(head, b""), -3);
    }
    assert_eq!(host.calls(), []);
}

#[test]
fn the_section_has_what_the_manifest_says_of_services() {
    const ALL: &[DeclaredService] = &[
        Mail::DECLARED,
        Payments::DECLARED,
        Printer::DECLARED,
        Spam::DECLARED,
    ];
    const LENGTH: usize = section_len(&["services"], &[], &[], ALL, &[]);
    let written = section::<LENGTH>(&["services"], &[], &[], black_box(ALL), &[]);
    assert_eq!(section_len(&[], &[], &[], black_box(ALL), &[]), LENGTH);
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3\n\
         service api.mail.example\nabout  Sends the confirmation\nabout  of an order.\nbearer mail\n\
         service pay.example:8443\nheader X-Api-Key\nsecret payments\nwait true\n\
         service [::1]:631\nuser shop-keeper\nsecret printer\n\
         service spam.example\n"
    );
    assert_eq!((Mail::HOST, Mail), ("api.mail.example", Mail));
}

/// The rules that stop the compiler are checked also while a program runs.
#[test]
fn declarations_are_checked() {
    let host = |host| DeclaredService {
        host,
        ..DeclaredService::NONE
    };
    let good = host("a.example");
    let with = |header, secret| DeclaredService {
        header: Some((header, secret)),
        ..good
    };
    let user = |user, secret| DeclaredService {
        user: Some((user, secret)),
        ..good
    };
    for service in [
        good,
        host("10.0.0.1:8080"),
        with("X-Key", "a"),
        user("a-b", "a"),
    ] {
        check_service(&service);
    }
    let twice = DeclaredService {
        bearer: Some("a"),
        ..with("X-Key", "a")
    };
    let bad = [
        host(""),
        host("A.example"),
        host("http://a.example"),
        host("a.example/"),
        host("*.example"),
        host("a.example:443"),
        with("", "a"),
        with("X-\n", "a"),
        with("X-Key", ""),
        user("", "a"),
        user("ü", "a"),
        user("a", "A"),
        user("a b", "a"),
        user("a:b", "a"),
        twice,
        DeclaredService {
            bearer: Some("A"),
            ..good
        },
        DeclaredService {
            bearer: Some("a"),
            ..user("a", "a")
        },
    ];
    for (number, bad) in bad.iter().enumerate() {
        assert!(
            catch_unwind(|| check_service(bad)).is_err(),
            "number {number} is not refused"
        );
    }
    check_services(&[good, host("b.example"), host("a.example:1")]);
    let same = [host("b.example"), good, good];
    assert!(catch_unwind(|| check_services(&same)).is_err());
}
