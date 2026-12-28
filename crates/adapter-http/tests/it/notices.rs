//! Contract tests of notices of new commits (specs/039-live-content-updates contracts/http.md): who is believed, what
//! is refused, and that nothing else is told.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use adapter_http::{IngressRules, Limits, Notices, Server};
use domain::address::NOTICE_ADDRESS;
use domain::ingress::RateLimit;
use domain::notice::{NoticeSecret, NoticeSender};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::fakes::FakeAnswers;
use testkit::http::{Connection, Reply};

use crate::ingress::request;
use crate::rate_limit::direct;
use crate::support::{Encrypted, OTHER_HOST, Running, limits, rules, same_machine};

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const HOST: &str = "Host: example.com";
/// What a sender sends, of which nothing matters.
const PUSH: &[u8] =
    br#"{"repository":{"clone_url":"https://evil.example/x.git"},"ref":"refs/heads/other"}"#;

fn secret() -> NoticeSecret {
    NoticeSecret::new(SecretValue::new(SECRET.into()).unwrap()).unwrap()
}

/// A server that takes notices of `sender`, and what it tells of them.
fn taking(sender: NoticeSender, limits: Limits, rules: IngressRules) -> (Running, Receiver<()>) {
    let (tell, told) = sync_channel(1);
    let notices = Notices::new(secret().key(sender).unwrap(), tell);
    let server = Server::bind(same_machine());
    let server = server.unwrap().taking(notices);
    let site = Running::ruled(server, limits, rules, FakeAnswers::default());
    (site, told)
}

fn github() -> (Running, Receiver<()>) {
    taking(NoticeSender::Github, limits(), rules())
}

/// The headers with which `sender` proves `message`, when the clock of a server shows about zero.
fn signed(sender: NoticeSender, message: &[u8]) -> Vec<String> {
    let key = secret().key(sender).unwrap();
    let headers = key.sign(message, "", Timestamp::UNIX_EPOCH).into_iter();
    headers
        .map(|(name, value)| format!("{name}: {value}"))
        .collect()
}

/// The head of a notice with `headers`.
fn head(headers: &[&str]) -> String {
    let line = format!("POST {NOTICE_ADDRESS} HTTP/1.1");
    request(&line, &[&[HOST], headers].concat())
}

/// Sends `message` with `headers`, and its length.
fn send(site: &Running, headers: &[String], message: &[u8]) -> Reply {
    let length = format!("Content-Length: {}", message.len());
    let headers = headers.iter().map(String::as_str).chain([length.as_str()]);
    let mut connection = Connection::open(site.address).unwrap();
    let head = head(&headers.collect::<Vec<_>>());
    connection.send_bytes(head.as_bytes()).unwrap();
    // The server may have refused it already.
    let _ = connection.send_bytes(message);
    connection.answer().unwrap()
}

/// Checks a page of the server's own that says nothing of repositories.
fn refused(reply: &Reply, status: u16) {
    assert_eq!(reply.status, status);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    for word in ["repository", "commit", "secret", "notice", "git"] {
        assert!(!reply.text().contains(word), "{word}: {}", reply.text());
    }
}

#[test]
fn a_notice_that_its_sender_proves_is_taken_and_told_once_however_many_come() {
    for sender in NoticeSender::ALL {
        let (site, told) = taking(sender, limits(), rules());
        for _ in 0..3 {
            let reply = send(&site, &signed(sender, PUSH), PUSH);
            assert_eq!((reply.status, reply.body.len()), (202, 0), "{sender}");
            assert_eq!(reply.header("cache-control"), Some("no-store"));
            assert_eq!(reply.header("connection"), None);
        }
        assert_eq!(told.try_iter().count(), 1, "{sender}");
        // Nothing of the site and no plugin was asked.
        assert_eq!((site.asked(), site.phases.driven().len()), (0, 0));
        // One that nobody waits for any more is answered as ever.
        drop(told);
        assert_eq!(send(&site, &signed(sender, PUSH), PUSH).status, 202);
    }
}

/// FR-004: which fault it is, is only in the log.
#[test]
fn whatever_is_wrong_with_a_proof_the_answer_is_the_same() {
    let (site, told) = github();
    let right = signed(NoticeSender::Github, PUSH);
    let mut replies = Vec::new();
    for headers in [
        Vec::new(),
        vec!["X-Hub-Signature-256: sha256=zz".to_owned()],
        signed(NoticeSender::Github, b"something else"),
        [right.clone(), right].concat(),
        signed(NoticeSender::Forgejo, PUSH),
        signed(NoticeSender::Gitlab, PUSH),
    ] {
        let mut reply = send(&site, &headers, PUSH);
        refused(&reply, 401);
        assert_eq!(reply.header("connection"), Some("close"));
        // The clock goes on between two requests.
        reply.headers.retain(|(name, _)| name != "date");
        replies.push(reply);
    }
    replies.dedup();
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(told.try_iter().count(), 0);
}

#[test]
fn a_message_that_would_not_be_believed_is_not_awaited() {
    let (site, _told) = github();
    for (headers, status) in [
        (vec!["Content-Length: 9".to_owned()], 401),
        // The size comes first.
        (vec!["Content-Length: 26214401".to_owned()], 413),
    ] {
        let mut connection = Connection::open(site.address).unwrap();
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        connection.send(&head(&headers)).unwrap();
        refused(&connection.answer().unwrap(), status);
        assert_eq!(connection.rest().unwrap(), b"");
    }
}

/// What GitHub sends at most is taken, and is larger than what anything else here takes.
#[test]
fn the_largest_notice_is_taken_and_a_byte_more_is_not() {
    let (site, told) = github();
    let mut message = vec![b' '; 25 * 1024 * 1024];
    let reply = send(&site, &signed(NoticeSender::Github, &message), &message);
    assert_eq!((reply.status, told.try_iter().count()), (202, 1));
    message.push(b' ');
    let headers = signed(NoticeSender::Github, &message);
    refused(&send(&site, &headers, &message), 413);
    // Without a stated length it is known only once so much came.
    let mut connection = Connection::open(site.address).unwrap();
    let headers = [headers[0].as_str(), "Transfer-Encoding: chunked"];
    connection.send(&head(&headers)).unwrap();
    let _ = connection.send(&format!("{:x}\r\n", message.len()));
    let _ = connection.send_bytes(&message);
    refused(&connection.answer().unwrap(), 413);
    assert_eq!(told.try_iter().count(), 0);
}

#[test]
fn a_notice_in_pieces_has_its_time_to_arrive() {
    let limits = Limits {
        message_time: Duration::from_millis(300),
        ..limits()
    };
    let (site, told) = taking(NoticeSender::Github, limits, rules());
    let right = signed(NoticeSender::Github, b"push");
    let head = head(&[&right[0], "Transfer-Encoding: chunked"]);
    let start = || {
        let mut connection = Connection::open(site.address).unwrap();
        connection.send(&head).unwrap();
        connection.send("2\r\npu\r\n").unwrap();
        connection
    };
    let mut whole = start();
    whole.send("2\r\nsh\r\n0\r\nX-After: 1\r\n\r\n").unwrap();
    assert_eq!(whole.answer().unwrap().status, 202);
    let mut slow = start();
    let reply = slow.answer().unwrap();
    refused(&reply, 408);
    assert_eq!(reply.header("connection"), Some("close"));
    let mut broken = start();
    broken.send("no length\r\n").unwrap();
    assert_eq!(broken.answer().unwrap().status, 400);
    assert_eq!(told.try_iter().count(), 1);
}

#[test]
fn four_are_read_at_once_and_a_fifth_is_told_to_come_back() {
    let (site, told) = github();
    let right = signed(NoticeSender::Github, PUSH);
    let length = format!("Content-Length: {}", PUSH.len());
    let mut reading: Vec<Connection> = Vec::new();
    for _ in 0..4 {
        let mut connection = Connection::open(site.address).unwrap();
        let headers = [&right[0], length.as_str(), "Expect: 100-continue"];
        connection.send(&head(&headers)).unwrap();
        // It is told to go on once it is being read.
        assert_eq!(connection.head().unwrap().status, 100);
        reading.push(connection);
    }
    let reply = send(&site, &right, PUSH);
    refused(&reply, 503);
    assert_eq!(reply.header("retry-after"), Some("1"));
    // One without a proof learns nothing of it.
    refused(&send(&site, &[], PUSH), 401);
    assert_eq!(site.get("/_whisper/health").status, 200);
    for connection in &mut reading {
        connection.send_bytes(PUSH).unwrap();
        assert_eq!(connection.answer().unwrap().status, 202);
    }
    assert_eq!(send(&site, &right, PUSH).status, 202);
    assert_eq!(told.try_iter().count(), 1);
}

#[test]
fn another_method_is_told_which_there_is() {
    let (site, told) = github();
    for method in ["GET", "PUT", "DELETE", "OPTIONS"] {
        let reply = site.ask(method, NOTICE_ADDRESS, &[]);
        refused(&reply, 405);
        assert_eq!(reply.header("allow"), Some("POST"), "{method}");
    }
    assert_eq!(told.try_iter().count(), 0);
}

#[test]
fn a_server_that_takes_none_has_nothing_there() {
    let site = Running::new(FakeAnswers::default());
    for method in ["GET", "POST"] {
        let mut there = site.ask(method, NOTICE_ADDRESS, &[]);
        let mut elsewhere = site.ask(method, "/_whisper/other", &[]);
        for reply in [&mut there, &mut elsewhere] {
            reply.headers.retain(|(name, _)| name != "date");
        }
        assert_eq!(there.status, 404);
        assert_eq!(there, elsewhere);
    }
    // A body has the limit of every address.
    let reply = site.ask("POST", NOTICE_ADDRESS, &["Content-Length: 2000000"]);
    assert_eq!(reply.status, 413);
}

#[test]
fn a_notice_is_no_way_around_the_checks() {
    let one = IngressRules {
        rate_limit: Some(RateLimit::new(1, Some(1)).unwrap()),
        ..rules()
    };
    let (site, told) = taking(NoticeSender::Github, limits(), direct(one));
    let right = signed(NoticeSender::Github, PUSH);
    assert_eq!(send(&site, &right, PUSH).status, 202);
    assert_eq!(send(&site, &right, PUSH).status, 429);
    assert_eq!(told.try_iter().count(), 1);
}

/// FR-006: over plain HTTP nobody proves anything.
#[test]
fn it_is_taken_over_https_only_and_at_the_sites_own_name() {
    let (tell, told) = sync_channel(1);
    let notices = Notices::new(secret().key(NoticeSender::Gitlab).unwrap(), tell);
    let site = Encrypted::taking(notices);
    let right = signed(NoticeSender::Gitlab, PUSH);
    let length = format!("Content-Length: {}", PUSH.len());
    let message = String::from_utf8(PUSH.to_vec()).unwrap();
    let text = |host: &str| {
        let line = format!("POST {NOTICE_ADDRESS} HTTP/1.1");
        request(&line, &[host, &right[0], &length]) + &message
    };
    let mut plain = Connection::open(site.plain).unwrap();
    plain.send(&text(HOST)).unwrap();
    let there = plain.answer().unwrap().status;
    let line = "POST /anything HTTP/1.1";
    let mut plain = Connection::open(site.plain).unwrap();
    plain.send(&request(line, &[HOST])).unwrap();
    assert_eq!(there, plain.answer().unwrap().status);
    let other = site.raw(&text(&format!("Host: {OTHER_HOST}")));
    assert_eq!(other.status, 308);
    assert_eq!(told.try_iter().count(), 0);
    assert_eq!(site.raw(&text(HOST)).status, 202);
    assert_eq!(told.try_iter().count(), 1);
    // Over HTTP/2, a large one is not taken for abuse.
    let large = vec![b' '; 3 * 1024 * 1024];
    let sender = site.http2();
    let address = format!("https://example.com{NOTICE_ADDRESS}");
    let headers = [("x-gitlab-token", SECRET)];
    let sent = sender.send("POST", &address, &headers, Some(&large));
    let reply = sender.answer(sent.unwrap()).unwrap();
    assert_eq!((reply.status, told.try_iter().count()), (202, 1));
}
