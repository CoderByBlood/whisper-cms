//! What services do wrong, and what their plugin is told (contracts/services.md, *Failures*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::{Duration, Instant};

use domain::service::{CallFailure, ServiceAnswerLimits};
use testkit::certificates::TestAuthority;
use testkit::service::{Answering, TestService};

use crate::support::{Attempted, Names, attempt, client, grant, result};

const NAME: &str = "api.mail.example";
const MOST: usize = ServiceAnswerLimits::CONTENT;

/// What comes of a call to a service that does this.
fn of(answering: Answering) -> Attempted {
    of_method("GET", answering)
}

fn of_method(method: &str, answering: Answering) -> Attempted {
    let service = TestService::start([answering], None).unwrap();
    let client = client(&TestAuthority::new().unwrap(), Names::here(&[NAME]));
    let host = format!("{NAME}:{}", service.address().port());
    let more = format!(r#""method":"{method}","path":"/","seconds":2"#);
    result(
        &client,
        attempt(&grant(&host, true, false), None, &more, b""),
    )
}

fn say(text: &str) -> Answering {
    Answering::Say(vec![text.as_bytes().to_vec()], Duration::ZERO)
}

#[test]
fn what_is_no_answer_is_told_as_such() {
    for text in [
        "220 mail.example ESMTP\r\n",
        "HTTP/1.1 abc\r\n\r\n",
        "HTTP/2 200\r\n\r\n",
        "HTTP/1.1 200 OK\r\nno header\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        "HTTP/1.1 101 Switching Protocols\r\nConnection: upgrade\r\nUpgrade: x\r\n\r\n",
        "HTTP/1.1 600 What\r\nContent-Length: 0\r\n\r\n",
    ] {
        assert_eq!(of(say(text)), Err(CallFailure::BadAnswer), "{text}");
    }
}

#[test]
fn an_answer_that_is_not_complete_is_told_as_such() {
    for text in [
        "",
        "HTTP/1.1 200 OK\r\nContent",
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabc",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nabc",
    ] {
        assert_eq!(of(say(text)), Err(CallFailure::BrokenOff), "{text}");
    }
}

#[test]
fn every_right_form_of_an_answer_is_one() {
    for (text, status, content) in [
        ("HTTP/1.1 200 OK\r\n\r\nto the end", 200, "to the end"),
        ("HTTP/1.0 404 Not Found\r\n\r\n", 404, ""),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1\r\nc\r\n0\r\nX-Late: 1\r\n\r\n",
            200,
            "abc",
        ),
        (
            "HTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\nHTTP/1.1 599 Odd\r\nContent-Length: 0\r\n\r\n",
            599,
            "",
        ),
    ] {
        let answer = of(say(text)).unwrap();
        assert_eq!(answer.status(), status, "{text}");
        assert_eq!(answer.content(), content.as_bytes(), "{text}");
    }
}

/// The answer to `HEAD` has the length of what it does not have.
#[test]
fn an_answer_without_its_content_is_one() {
    let head = say("HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n");
    let answer = of_method("HEAD", head).unwrap();
    assert_eq!(answer.content(), b"");
}

#[test]
fn an_answer_may_be_as_large_as_the_limit_and_no_larger() {
    let too_large = Err(CallFailure::TooLarge);
    let full = vec![b'a'; MOST];
    let over = vec![b'a'; MOST + 1];
    let length = |answer: Attempted| answer.map(|answer| answer.content().len());
    assert_eq!(length(of(Answering::with("200 OK", "", &full))), Ok(MOST));
    assert_eq!(length(of(Answering::with("200 OK", "", &over))), too_large);
    // Without saying how long it is.
    let head = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    let open = |content: &[u8]| Answering::Say(vec![[&head, content].concat()], Duration::ZERO);
    assert_eq!(length(of(open(&full))), Ok(MOST));
    assert_eq!(length(of(open(&over))), too_large);
    // What says that it is too long is not read.
    let announced = say("HTTP/1.1 200 OK\r\nContent-Length: 1048577\r\n\r\n");
    assert_eq!(length(of(announced)), too_large);
    assert_eq!(
        length(of(Answering::Endless(head, vec![b'a'; 9_999]))),
        too_large
    );
}

#[test]
fn a_head_may_be_as_large_as_its_limits() {
    let with = |headers: &str| of(Answering::with("200 OK", headers, b""));
    // One more is `Content-Length`.
    assert!(with(&"a: b\r\n".repeat(99)).is_ok());
    assert_eq!(with(&"a: b\r\n".repeat(100)), Err(CallFailure::TooLarge));
    let most = ServiceAnswerLimits::HEADER_BYTES - "a".len() - "content-length0".len();
    let long = |length: usize| with(&format!("a: {}\r\n", "b".repeat(length)));
    assert!(long(most).is_ok());
    assert_eq!(long(most + 1), Err(CallFailure::TooLarge));
    // What is around the headers has its limit too.
    let reason = "a".repeat(ServiceAnswerLimits::HEADER_BYTES + (8 << 10));
    let wordy = Answering::with(&format!("200 {reason}"), "", b"");
    assert_eq!(of(wordy), Err(CallFailure::TooLarge));
    let endless = Answering::Endless(b"HTTP/1.1 200 OK\r\n".to_vec(), b"a: b\r\n".to_vec());
    assert_eq!(of(endless), Err(CallFailure::TooLarge));
}

/// The time is that of the whole call, also when there is always a little more.
#[test]
fn a_call_ends_when_its_time_is_over() {
    let late = Err(CallFailure::TimedOut { sent: true });
    let head = b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n".to_vec();
    let drops = [vec![head], vec![b"a".to_vec(); 200]].concat();
    let slow = Answering::Say(drops, Duration::from_millis(50));
    for answering in [Answering::Silent, slow] {
        let began = Instant::now();
        assert_eq!(of(answering), late);
        let took = began.elapsed();
        assert!(
            (Duration::from_secs(2)..Duration::from_secs(4)).contains(&took),
            "{took:?}"
        );
    }
}

/// Before the service proved its name, nothing was sent.
#[test]
fn a_call_that_was_not_sent_says_so() {
    let service = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let client = client(&TestAuthority::new().unwrap(), Names::here(&[NAME]));
    let host = format!("{NAME}:{}", service.local_addr().unwrap().port());
    let more = r#""method":"POST","path":"/","seconds":1"#;
    let result = result(&client, attempt(&grant(&host, true, true), None, more, b""));
    assert_eq!(result, Err(CallFailure::TimedOut { sent: false }));
}
