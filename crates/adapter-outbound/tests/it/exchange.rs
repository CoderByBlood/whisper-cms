//! What a service gets, and what of its answer comes back (contracts/services.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::Duration;

use domain::certificate::CertificatePair;
use domain::service::{CallFailure, WrittenKey, WrittenUser};
use jiff::Timestamp;
use testkit::certificates::{KeyKind, TestAuthority};
use testkit::conformance::service_caller::{self, ServiceSamples};
use testkit::service::{Answering, Received, TestService};

use crate::support::{Names, attempt, client, grant, result};

const NAME: &str = "api.mail.example";
const SECRET: &str = "open-sesame/17+";

/// A service named [`NAME`], or by its address, that encrypts if `encrypted`, and its host.
fn service(answers: Vec<Answering>, encrypted: bool) -> (TestService, TestAuthority, String) {
    let authority = TestAuthority::new().unwrap();
    let pair = encrypted.then(|| authority.valid(&[NAME, "127.0.0.1"]).unwrap());
    let service = TestService::start(answers, pair.as_ref()).unwrap();
    let host = format!("{NAME}:{}", service.address().port());
    (service, authority, host)
}

/// What a service with `answering` gives for a call that has `more`.
fn once(answering: Answering, more: &str) -> crate::support::Attempted {
    let (service, authority, host) = service(vec![answering], true);
    let client = client(&authority, Names::here(&[NAME]));
    let ready = attempt(&grant(&host, true, true), None, more, b"");
    let result = result(&client, ready);
    assert_eq!(service.received().len(), 1);
    result
}

#[test]
fn the_client_honors_the_contract() {
    let (echo, authority, host) = service(vec![Answering::Echo], true);
    let pair = authority.valid(&["silent.example"]).unwrap();
    let silent = TestService::start([Answering::Silent], Some(&pair)).unwrap();
    let names = Names::here(&[NAME, "silent.example", "inside.example"]);
    let services = ServiceSamples {
        echo: grant(&host, true, true),
        silent: grant(
            &format!("silent.example:{}", silent.address().port()),
            true,
            true,
        ),
        nowhere: grant("nowhere.example", false, true),
        forbidden: grant(
            &format!("inside.example:{}", echo.address().port()),
            false,
            true,
        ),
    };
    let client = client(&authority, names);
    service_caller::check(&client, &services).unwrap();
    // Nobody was connected to for the last two.
    assert_eq!((echo.connections(), silent.connections()), (2, 1));
}

/// The same over a connection that is not encrypted, as an operator may permit in the own network.
#[test]
fn a_service_of_the_own_network_may_be_called_without_encryption() {
    let (service, authority, host) = service(vec![Answering::Echo], false);
    let client = client(&authority, Names::here(&[NAME]));
    let more = r#""method":"POST","path":"/a""#;
    let answer = result(
        &client,
        attempt(&grant(&host, true, false), None, more, b"b"),
    )
    .unwrap();
    assert_eq!(answer.content(), b"POST /a\nb");
    assert_eq!(service.received()[0].header("host"), [host.as_str()]);
}

/// What the service got of a call with `key` and `more`.
fn received(key: Option<WrittenKey<'_>>, more: &str, message: &[u8]) -> (Received, String) {
    let answer = Answering::with("204 No Content", "", b"");
    let (service, authority, host) = service(vec![answer], true);
    let client = client(&authority, Names::here(&[NAME]));
    let key = key.map(|key| (key, SECRET));
    let ready = attempt(&grant(&host, true, true), key, more, message);
    assert_eq!(result(&client, ready).unwrap().status(), 204);
    (service.received().remove(0), host)
}

#[test]
fn a_service_gets_what_the_plugin_said_and_what_every_call_has() {
    let more = r#""method":"POST","path":"/v1/send?a=b%20c&d","headers":
        [["Content-Type","application/json"],["X-Two","1"],["x-two","2"]],"note":"17""#;
    let (received, host) = received(None, more, b"\0\xffmessage");
    assert_eq!(received.line, "POST /v1/send?a=b%20c&d HTTP/1.1");
    assert_eq!(received.message, b"\0\xffmessage");
    let mut headers = received.headers;
    headers.sort();
    let expected = [
        ("accept-encoding", "identity"),
        ("connection", "close"),
        ("content-length", "9"),
        ("content-type", "application/json"),
        ("host", &host),
        ("user-agent", "WhisperCMS (acme/caller)"),
        ("x-two", "1"),
        ("x-two", "2"),
    ];
    let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(headers, expected);
}

#[test]
fn every_method_reaches_the_service() {
    for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"] {
        let (received, _) = received(None, &format!(r#""method":"{method}","path":"/""#), b"");
        assert_eq!(received.line, format!("{method} / HTTP/1.1"));
    }
}

/// Every character that a plugin may write in a path arrives, those that no address may have as `%3C`.
#[test]
fn every_path_that_is_permitted_reaches_the_service() {
    let all: String = ('!'..='~').filter(|one| !"#\\?".contains(*one)).collect();
    let path = format!("//{all}?{all}?");
    let more = format!(r#""method":"GET","path":"{}""#, path.replace('"', "\\\""));
    let (received, _) = received(None, &more, b"");
    let mut expected = path;
    for (one, sent) in [
        ("\"", "%22"),
        ("<", "%3C"),
        (">", "%3E"),
        ("^", "%5E"),
        ("`", "%60"),
        ("{", "%7B"),
        ("|", "%7C"),
        ("}", "%7D"),
    ] {
        expected = expected.replace(one, sent);
    }
    assert_eq!(received.line, format!("GET {expected} HTTP/1.1"));
}

#[test]
fn a_key_is_sent_in_each_way() {
    let bearer = WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    };
    let header = WrittenKey {
        header: Some("X-Api-Key"),
        secret: Some("mail"),
        ..WrittenKey::default()
    };
    let user = WrittenKey {
        user: Some(WrittenUser("api")),
        secret: Some("mail"),
        ..WrittenKey::default()
    };
    for (key, name, value) in [
        (bearer, "authorization", "Bearer open-sesame/17+"),
        (header, "x-api-key", SECRET),
        (user, "authorization", "Basic YXBpOm9wZW4tc2VzYW1lLzE3Kw=="),
    ] {
        let (received, _) = received(Some(key), r#""method":"GET","path":"/""#, b"");
        assert_eq!(received.header(name), [value]);
    }
}

#[test]
fn an_answer_with_the_key_is_not_given_to_the_plugin() {
    let key = WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    };
    let answers = [
        Answering::with("400 Bad Request", "", b"You sent: Bearer open-sesame/17+"),
        Answering::with("200 OK", "X-Echo: open-sesame%2F17%2B\r\n", b""),
        Answering::with("200 OK", "", b"open-sesame"),
    ];
    let expected = [
        Err(CallFailure::GaveKey),
        Err(CallFailure::GaveKey),
        Ok(200),
    ];
    for (answer, expected) in answers.into_iter().zip(expected) {
        let (_service, authority, host) = service(vec![answer], true);
        let client = client(&authority, Names::here(&[NAME]));
        let more = r#""method":"GET","path":"/""#;
        let ready = attempt(&grant(&host, true, true), Some((key, SECRET)), more, b"");
        let result = result(&client, ready);
        assert_eq!(result.map(|answer| answer.status()), expected);
    }
}

#[test]
fn a_compressed_answer_is_none() {
    let answer = Answering::with("200 OK", "Content-Encoding: gzip\r\n", b"\x1f\x8b");
    let result = once(answer, r#""method":"GET","path":"/""#);
    assert_eq!(result, Err(CallFailure::BadAnswer));
}

/// Redirects are answers, and what a service wants to be remembered is given to the plugin.
#[test]
fn a_redirect_is_not_followed_and_no_cookie_is_kept() {
    let headers = "Location: /elsewhere\r\nSet-Cookie: a=b\r\nX-Raw: \u{e9}\r\n";
    let away = Answering::with("302 Found", headers, "\u{e9}".as_bytes());
    let (service, authority, host) = service(vec![away, Answering::Echo], true);
    let client = client(&authority, Names::here(&[NAME]));
    let grant = grant(&host, true, true);
    let more = r#""method":"GET","path":"/""#;
    let answer = result(&client, attempt(&grant, None, more, b"")).unwrap();
    assert_eq!(answer.status(), 302);
    let header = |name: &str| {
        let headers = answer.headers().iter();
        let mut named = headers.filter(|(one, _)| one == name);
        named.next().map(|(_, value)| value.as_str())
    };
    assert_eq!(header("location"), Some("/elsewhere"));
    assert_eq!(header("set-cookie"), Some("a=b"));
    assert_eq!(header("x-raw"), Some("\u{e9}"));
    assert_eq!(answer.content(), "\u{e9}".as_bytes());
    assert_eq!(service.received().len(), 1);

    result(&client, attempt(&grant, None, more, b"")).unwrap();
    let received = service.received();
    assert_eq!(received[1].header("cookie"), [""; 0]);
    // Nothing is shared between calls.
    assert_eq!(service.connections(), 2);
}

#[test]
fn a_service_must_prove_its_name() {
    let authority = TestAuthority::new().unwrap();
    let other = TestAuthority::new().unwrap();
    let day = Duration::from_hours(24);
    let now = Timestamp::now();
    let validity = (now - day * 60, now - day * 30);
    let old = authority.certificate(&[NAME], validity, KeyKind::Ecdsa);
    let proves = |pair: &CertificatePair, host: &str| {
        let service = TestService::start([Answering::Echo], Some(pair)).unwrap();
        let client = client(&authority, Names::here(&[NAME]));
        let host = format!("{host}:{}", service.address().port());
        // Windows looks on the internet for an authority that it does not know, for up to ten seconds, which is as long
        // as a call may take that does not say how long.
        let more = r#""method":"POST","path":"/","seconds":30"#;
        let result = result(
            &client,
            attempt(&grant(&host, true, true), None, more, b"m"),
        );
        // Nothing of the call is sent to somebody else.
        assert_eq!(service.received().len(), usize::from(result.is_ok()));
        result.map(|answer| answer.status())
    };
    let right = authority.valid(&[NAME, "127.0.0.1"]).unwrap();
    assert_eq!(proves(&right, NAME), Ok(200));
    assert_eq!(proves(&right, "127.0.0.1"), Ok(200));
    let refused = Err(CallFailure::BadCertificate);
    assert_eq!(proves(&old.unwrap(), NAME), refused);
    assert_eq!(
        proves(&authority.valid(&["other.example"]).unwrap(), NAME),
        refused
    );
    assert_eq!(proves(&other.valid(&[NAME]).unwrap(), NAME), refused);
}

/// A service that does not encrypt is not called without it.
#[test]
fn a_service_that_cannot_encrypt_is_not_called() {
    let (service, authority, host) = service(vec![Answering::Echo], false);
    let client = client(&authority, Names::here(&[NAME]));
    let more = r#""method":"GET","path":"/","seconds":3"#;
    let result = result(&client, attempt(&grant(&host, true, true), None, more, b""));
    assert!(
        matches!(
            result,
            Err(CallFailure::BadCertificate | CallFailure::TimedOut { sent: false })
        ),
        "{result:?}"
    );
    let received = service.received();
    assert!(received.iter().all(|one| !one.line.contains("HTTP")));
}
