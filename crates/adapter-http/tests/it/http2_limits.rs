//! Contract tests of what a connection of HTTP/2 may do (specs/019-ingress-controller FR-041, research
//! R15): one for each known attack, and for what must not be taken for one.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::time::{Duration, Instant};

use adapter_http::Limits;
use domain::media::MediaType;
use testkit::fakes::{FakeAnswers, Gate, page};
use testkit::http2::{Frame, Frames, frame, head, kind};

use crate::endpoints::{PLACE, phases};
use crate::support::{Encrypted, HOST, Rules, limits, rules};

const CANCEL: [u8; 4] = [0, 0, 0, 8];

fn site(limits: Limits) -> Encrypted {
    site_with(limits, FakeAnswers::default())
}

/// A site that has `answers` too.
fn site_with(limits: Limits, answers: FakeAnswers) -> Encrypted {
    let answers =
        answers
            .with("/", page("hello"))
            .with_file("/large", &vec![7; 400_000], MediaType::UNKNOWN);
    Encrypted::by(
        Rules {
            rate_limit: None,
            ..rules()
        },
        limits,
        answers,
    )
}

/// A connection that sends any frame, and tells the server `settings`.
fn frames(site: &Encrypted, settings: &[(u16, u32)]) -> Frames {
    Frames::open(site.site.address, HOST, &site.client(&["h2"]), settings).unwrap()
}

/// The head of a request for `path`.
fn asks(path: &str) -> Vec<u8> {
    head(&[
        (":method", "GET"),
        (":scheme", "https"),
        (":path", path),
        (":authority", "example.com"),
    ])
}

/// Sends `more`, made for the number of each round, until the server closes the connection; then others
/// are still answered.
fn is_closed(site: &Encrypted, mut frames: Frames, more: impl Fn(u32) -> Vec<u8>) {
    let started = Instant::now();
    for round in 0.. {
        if frames.send_all(&more(round)).is_err() {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "it goes on");
    }
    let browser = site.http2();
    let reply = browser.ask("GET", "https://example.com/", &[]).unwrap();
    assert_eq!(reply.status, 200);
}

/// The number of the request in a round.
fn stream(round: u32) -> u32 {
    round * 2 + 1
}

#[test]
fn requests_cancelled_at_once_end_the_connection() {
    let site = site(limits());
    let request = asks("/large");
    is_closed(&site, frames(&site, &[]), |round| {
        let stream = stream(round);
        [
            frame(kind::HEADERS, 0x5, stream, &request),
            frame(kind::RST_STREAM, 0, stream, &CANCEL),
        ]
        .concat()
    });
}

#[test]
fn requests_cancelled_after_they_were_accepted_end_the_connection() {
    let few = Limits {
        cancelled: 5,
        ..limits()
    };
    let site = site(few);
    // The answers cannot be sent, so that every request is cancelled before it is finished.
    let mut frames = frames(&site, &[(4, 0)]);
    let request = asks("/large");
    let mut cancelled = 0;
    let closed = (0..50).any(|round| {
        let stream = stream(round);
        let sent = frames
            .send(kind::HEADERS, 0x5, stream, &request)
            .and_then(|()| {
                loop {
                    // Its head came, so the request was accepted.
                    let frame = frames.read()?;
                    if frame.stream == stream {
                        break Ok(());
                    }
                }
            })
            .and_then(|()| frames.send(kind::RST_STREAM, 0, stream, &CANCEL));
        cancelled += u32::from(sent.is_ok());
        sent.is_err()
    });
    assert!(closed);
    assert!(cancelled > 5, "{cancelled}");
}

#[test]
fn requests_that_the_server_is_made_to_give_up_end_the_connection() {
    let site = site(limits());
    let request = asks("/large");
    is_closed(&site, frames(&site, &[(4, 0)]), |round| {
        let stream = stream(round);
        [
            frame(kind::HEADERS, 0x5, stream, &request),
            // To let nothing more be sent is an error of the visitor's.
            frame(kind::WINDOW_UPDATE, 0, stream, &[0, 0, 0, 0]),
        ]
        .concat()
    });
}

#[test]
fn a_head_without_end_ends_the_connection() {
    let site = site(limits());
    let mut open = frames(&site, &[]);
    open.send(kind::HEADERS, 0x1, 1, &asks("/")).unwrap();
    let more = head(&[("x-more", "a")]);
    is_closed(&site, open, |_| {
        frame(kind::CONTINUATION, 0, 1, &more).repeat(10)
    });
    // Also when nothing is in it.
    let mut open = frames(&site, &[]);
    open.send(kind::HEADERS, 0x1, 1, &asks("/")).unwrap();
    is_closed(&site, open, |_| {
        frame(kind::CONTINUATION, 0, 1, &[]).repeat(10)
    });
}

#[test]
fn a_small_head_that_unpacks_to_a_large_one_is_refused() {
    let site = site(limits());
    let mut open = frames(&site, &[]);
    // A header of 4,000 bytes that the server is asked to remember, and then named again and again.
    let value = "a".repeat(4_000);
    let mut bomb = asks("/");
    let mut field = head(&[("x-bomb", &value)]);
    field[0] = 0x40;
    bomb.extend(field);
    bomb.extend([0xbe; 4_000]);
    open.send(kind::HEADERS, 0x5, 1, &bomb).unwrap();
    let answer = loop {
        match open.read() {
            Ok(frame) if frame.stream == 1 || frame.kind == kind::GOAWAY => break Some(frame),
            Ok(_) => {}
            Err(_) => break None,
        }
    };
    let found = answer.is_some_and(|frame| {
        frame.kind == kind::HEADERS && testkit::http2::status(&frame.content) == Some(200)
    });
    assert!(!found);
    assert_eq!(site.site.asked(), 0);
}

#[test]
fn bodies_in_countless_small_pieces_end_the_connection() {
    let site = site(limits());
    for content in [&b""[..], b"a"] {
        let mut open = frames(&site, &[]);
        open.send(kind::HEADERS, 0x4, 1, &asks("/")).unwrap();
        is_closed(&site, open, |_| {
            frame(kind::DATA, 0, 1, content).repeat(100)
        });
    }
}

#[test]
fn countless_frames_without_a_purpose_end_the_connection() {
    let site = site(limits());
    for (kind, stream, content) in [
        (kind::PING, 0, &[0; 8][..]),
        (kind::SETTINGS, 0, &[]),
        (kind::SETTINGS, 0, &[0, 4, 0, 1, 0, 0]),
        (kind::PRIORITY, 3, &[0, 0, 0, 0, 1]),
        (kind::WINDOW_UPDATE, 0, &[0, 0, 0, 1]),
        // A kind that does not exist is ignored.
        (99, 0, &[0; 100]),
    ] {
        is_closed(&site, frames(&site, &[]), |_| {
            frame(kind, 0, stream, content).repeat(100)
        });
    }
}

#[test]
fn answers_that_nobody_reads_end_the_connection() {
    let short = Limits {
        unread: Duration::from_millis(500),
        ..limits()
    };
    let site = site(short);
    let started = Instant::now();
    let mut open = frames(&site, &[(4, 0)]);
    for round in 0..10 {
        open.send(kind::HEADERS, 0x5, stream(round), &asks("/large"))
            .unwrap();
    }
    let seen = open.rest().unwrap();
    assert!(started.elapsed() >= Duration::from_millis(500));
    let heads = |frame: &&Frame| frame.kind == kind::HEADERS;
    assert_eq!(seen.iter().filter(heads).count(), 10);
}

#[test]
fn a_connection_without_requests_is_closed_after_its_time() {
    let short = Limits {
        head_time: Duration::from_millis(500),
        unread: Duration::from_millis(500),
        ..limits()
    };
    let site = site(short);
    let started = Instant::now();
    let mut open = frames(&site, &[]);
    let seen = open.rest().unwrap();
    // It stays although it is asked to leave, and is closed after a while more.
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert!(seen.iter().any(|frame| frame.kind == kind::GOAWAY));

    let browser = site.http2();
    let ask = || browser.ask("GET", "https://example.com/", &[]);
    assert_eq!(ask().unwrap().status, 200);
    std::thread::sleep(Duration::from_secs(2));
    assert!(ask().is_err());
}

#[test]
fn a_visitor_is_not_cut_off_for_an_answer_that_takes_long() {
    let short = Limits {
        head_time: Duration::from_millis(200),
        unread: Duration::from_millis(200),
        ..limits()
    };
    let gate = Gate::default();
    let slow = FakeAnswers::default().waiting("/slow", &gate);
    let site = site_with(short, slow);
    let browser = site.http2();
    let address = "https://example.com/slow";
    let pending = browser.send("GET", address, &[], None).unwrap();
    gate.reached(1);
    std::thread::sleep(Duration::from_secs(1));
    gate.open();
    assert_eq!(browser.answer(pending).unwrap().status, 200);
}

#[test]
fn an_answer_before_the_end_of_a_request_ends_it_without_an_error() {
    let site = site(limits());
    let mut open = frames(&site, &[]);
    let post = head(&[
        (":method", "POST"),
        (":scheme", "https"),
        (":path", "/"),
        (":authority", "example.com"),
    ]);
    // More of the request would follow (RFC 9113, section 8.1).
    open.send(kind::HEADERS, 0x4, 1, &post).unwrap();
    let mut answered = false;
    let reset = loop {
        let frame = open.read().unwrap();
        answered |= frame.kind == kind::DATA && frame.flags & 1 == 1;
        if frame.kind == kind::RST_STREAM {
            break frame.content;
        }
    };
    assert!(answered, "the answer comes first");
    assert_eq!(reset, [0; 4], "NO_ERROR");
}

#[test]
fn only_so_many_requests_are_taken_at_the_same_moment() {
    let site = site(limits());
    let mut open = frames(&site, &[]);
    let settings = loop {
        let frame = open.read().unwrap();
        if frame.kind == kind::SETTINGS && frame.flags == 0 {
            break frame.content;
        }
    };
    let streams = settings
        .chunks(6)
        .find(|setting| setting[..2] == [0, 3])
        .map(|setting| setting[2..].to_vec());
    assert_eq!(streams, Some(vec![0, 0, 0, 100]));
}

#[test]
fn what_browsers_do_is_not_taken_for_an_attack() {
    let site = site(Limits {
        cancelled: 10,
        ..limits()
    });
    // Leaving a page, again and again, while most of it is seen.
    let browser = site.http2();
    let large = "https://example.com/large";
    for _ in 0..30 {
        drop(browser.send("GET", large, &[], None).unwrap());
        for _ in 0..2 {
            let reply = browser.ask("GET", large, &[]).unwrap();
            assert_eq!(reply.body.len(), 400_000);
        }
    }
    // A long download, over which the browser says again and again that it read some.
    for _ in 0..100 {
        assert_eq!(browser.ask("GET", large, &[]).unwrap().status, 200);
    }
}

/// About `bytes` that have no purpose, in frames of a kind that does not exist.
fn useless(bytes: usize) -> Vec<u8> {
    frame(99, 0, 0, &[0; 991]).repeat(bytes / 1_000)
}

/// Whether the server still answers over the connection of `frames`.
fn is_open(frames: &mut Frames) -> bool {
    let asked = frames.send(kind::PING, 0, 0, &[7; 8]);
    asked.is_ok()
        && loop {
            match frames.read() {
                Ok(frame) if frame.kind == kind::PING && frame.flags & 1 == 1 => break true,
                Ok(frame) if frame.kind == kind::GOAWAY => break false,
                Ok(_) => {}
                Err(_) => break false,
            }
        }
}

/// A connection may send some bytes for each request, and some for what it was sent.
#[test]
fn each_request_and_what_was_sent_for_it_allow_some_bytes() {
    let few = Limits {
        idle_bytes: 8 * 1024,
        ..limits()
    };
    let site = site(few);
    let downloaded = || {
        let mut frames = frames(&site, &[(4, 1 << 30)]);
        let room = (1_u32 << 30).to_be_bytes();
        frames.send(kind::WINDOW_UPDATE, 0, 0, &room).unwrap();
        frames.send(kind::HEADERS, 0x5, 1, &asks("/large")).unwrap();
        loop {
            let frame = frames.read().unwrap();
            if frame.kind == kind::DATA && frame.flags & 1 == 1 {
                break frames;
            }
        }
    };
    // 8 KiB, 32 KiB for the request, and 6 KiB for the 400,000 bytes: about 47,000.
    let mut frames = downloaded();
    frames.send_all(&useless(43_500)).unwrap();
    assert!(is_open(&mut frames));
    let mut frames = downloaded();
    let _ = frames.send_all(&useless(49_000));
    assert!(!is_open(&mut frames));
}

#[test]
fn as_many_requests_as_may_be_cancelled_do_not_end_the_connection() {
    let few = Limits {
        cancelled: 5,
        ..limits()
    };
    let site = site(few);
    // The answers cannot be sent, so that no request is finished.
    let mut frames = frames(&site, &[(4, 0)]);
    for round in 0..5 {
        let stream = stream(round);
        frames
            .send(kind::HEADERS, 0x5, stream, &asks("/large"))
            .unwrap();
        while frames.read().unwrap().stream != stream {}
        frames.send(kind::RST_STREAM, 0, stream, &CANCEL).unwrap();
    }
    for _ in 0..3 {
        assert!(is_open(&mut frames));
    }
}

/// Someone who sees as many answers as they leave is no attacker, however many those are.
#[test]
fn as_many_cancelled_requests_as_finished_ones_do_not_end_the_connection() {
    let few = Limits {
        cancelled: 5,
        ..limits()
    };
    let site = site(few);
    let mut frames = frames(&site, &[]);
    for round in 0..6 {
        let stream = stream(round);
        frames.send(kind::HEADERS, 0x5, stream, &asks("/")).unwrap();
        loop {
            let frame = frames.read().unwrap();
            if (frame.kind, frame.flags & 1, frame.stream) == (kind::DATA, 1, stream) {
                break;
            }
        }
    }
    // These are larger than what may be sent without being asked for more.
    for round in 6..12 {
        let stream = stream(round);
        frames
            .send(kind::HEADERS, 0x5, stream, &asks("/large"))
            .unwrap();
        while frames.read().unwrap().stream != stream {}
        frames.send(kind::RST_STREAM, 0, stream, &CANCEL).unwrap();
    }
    for _ in 0..3 {
        assert!(is_open(&mut frames));
    }
}

/// Sends a message of 1 MiB to an endpoint, but its last byte, as the server makes room for it.
fn large_message(site: &Encrypted) -> Frames {
    let mut frames = frames(site, &[]);
    let request = head(&[
        (":method", "POST"),
        (":scheme", "https"),
        (":path", &format!("{PLACE}large/1")),
        (":authority", HOST),
    ]);
    frames.send(kind::HEADERS, 0x4, 1, &request).unwrap();
    // Those of the connection and of the request, until the server says more (RFC 9113, section 6.9.2).
    let (mut connection, mut message) = (65_535, 65_535);
    let mut left = (1 << 20) - 1;
    while left > 0 {
        let piece = left.min(16_000);
        if connection.min(message) < piece {
            let frame = frames.read().unwrap();
            if frame.kind == kind::WINDOW_UPDATE {
                let more = u32::from_be_bytes(frame.content.try_into().unwrap());
                let room = if frame.stream == 0 {
                    &mut connection
                } else {
                    &mut message
                };
                *room += more as usize;
            }
            continue;
        }
        frames.send(kind::DATA, 0, 1, &vec![b'a'; piece]).unwrap();
        connection -= piece;
        message -= piece;
        left -= piece;
    }
    frames
}

/// A message may have a quarter more around its pieces.
#[test]
fn a_message_allows_what_is_around_its_pieces() {
    let rules = Rules {
        rate_limit: None,
        ..rules()
    };
    let site = Encrypted::serving(rules, limits(), phases(None));
    // Besides the message these are 256 KiB, 32 KiB for the request, and 256 KiB for the message.
    let mut frames = large_message(&site);
    frames.send_all(&useless(400_000)).unwrap();
    assert!(is_open(&mut frames));
    frames.send(kind::DATA, 0x1, 1, b"a").unwrap();
    let answer = loop {
        let frame = frames.read().unwrap();
        if frame.kind == kind::HEADERS {
            break testkit::http2::status(&frame.content);
        }
    };
    assert_eq!(answer, Some(200));
    let mut frames = large_message(&site);
    let _ = frames.send_all(&useless(700_000));
    assert!(!is_open(&mut frames));
}
