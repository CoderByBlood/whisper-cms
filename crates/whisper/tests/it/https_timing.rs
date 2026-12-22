//! `whisper serve` over HTTPS answers, idles, remembers, renews, and withstands attacks within the
//! bounds of specs/019-ingress-controller SC-004, SC-010, SC-011, and SC-013. As in `serve_timing`,
//! builds with debug assertions have ten times as long. Unix only, for `ps`.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use jiff::SignedDuration;
use rustls::ClientConfig;
use testkit::acme::AcmeServer;
use testkit::certificates::TestAuthority;
use testkit::http::Connection;
use testkit::http2::{Frames, Http2, Windows, frame, head, kind};

use crate::serve_automatic::Scene;
use crate::serve_https::{BASE, visit};
use crate::serve_timing::{
    Ask, MEASURING, ONE_EACH, SLACK, a_million_visitors, address, fifty_visitors, over, site_with,
    usage,
};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

const HOST: &str = "example.com";

/// The most memory that an attack or a million visitors may add, in kilobytes.
const MORE: u64 = 16 * 1024;

/// A site over HTTPS with its own certificate, and who trusts it.
struct Encrypted {
    _site: Site,
    server: Serving,
    authority: TestAuthority,
}

impl Encrypted {
    fn new(settings: &str, posts: usize, commits: usize) -> Self {
        let toml = site_toml(ONE).replace("http://localhost:8080/", BASE) + settings;
        let site = site_with(&toml, posts, commits);
        let authority = TestAuthority::new().unwrap();
        site.certificate("site", &authority.valid(&[HOST]).unwrap());
        site.server_settings("[server.certificate]\nchain = \"site.pem\"\nkey = \"site.key\"\n");
        // As in `serve_timing`, what building the index takes is not counted.
        Serving::start(&site, &[]).kill();
        Self {
            server: Serving::start(&site, &[]),
            _site: site,
            authority,
        }
    }

    fn client(&self, protocol: &str) -> Arc<ClientConfig> {
        self.authority
            .client(rustls::ALL_VERSIONS, &[protocol])
            .unwrap()
    }

    /// How `visitor` asks with HTTP/1.1.
    fn http1(&self, visitor: usize) -> impl Ask + use<> {
        let client = self.client("http/1.1");
        let connection = Connection::encrypted(self.server.address, HOST, &client).unwrap();
        over(connection, visitor)
    }

    /// How `visitor` asks with HTTP/2.
    fn http2(&self, visitor: usize) -> impl Ask + use<> {
        let browser = Http2::open(
            self.server.address,
            HOST,
            &self.client("h2"),
            Windows::BROWSER,
        )
        .unwrap();
        move |target: &str| {
            let from = address(visitor).to_string();
            let address = format!("https://{HOST}{target}");
            let headers = [("x-forwarded-for", from.as_str())];
            browser.ask("GET", &address, &headers).unwrap()
        }
    }

    /// The server's memory in kilobytes.
    fn memory(&self) -> u64 {
        usage(self.server.child.id()).0
    }
}

#[test]
fn fifty_visitors_are_answered_in_fifty_milliseconds_with_both_protocols() {
    let _measuring = MEASURING.lock();
    let site = Encrypted::new("", 10_000, 10);
    let first = fifty_visitors(|visitor| site.http1(visitor));
    assert!(first < Duration::from_millis(50) * SLACK, "{first:?}");
    let second = fifty_visitors(|visitor| site.http2(visitor));
    assert!(second < Duration::from_millis(50) * SLACK, "{second:?}");
    println!("HTTP/1.1 {first:?}, HTTP/2 {second:?}");
}

#[test]
fn an_idle_server_takes_little_memory() {
    let _measuring = MEASURING.lock();
    let site = Encrypted::new("", 1_000, 300);
    for round in 0..10 {
        let (mut first, mut second) = (site.http1(round), site.http2(round));
        for index in 0..50 {
            let target = format!("/2026/01/01/p{}/", round * 50 + index);
            assert_eq!(first(&target).status, 200);
            assert_eq!(second(&target).status, 200);
        }
    }
    thread::sleep(Duration::from_secs(1));
    let memory = site.memory();
    println!("idle with {memory} KB");
    assert!(memory < 50 * 1024, "{memory} KB");
}

#[test]
fn a_million_visitors_take_little_memory_over_https() {
    let _measuring = MEASURING.lock();
    let site = Encrypted::new(ONE_EACH, 10, 1);
    let client = site.client("http/1.1");
    let address = site.server.address;
    a_million_visitors(&site.server, || {
        Connection::encrypted(address, HOST, &client).unwrap()
    });
}

#[test]
fn three_renewals_go_unnoticed() {
    let _measuring = MEASURING.lock();
    let scene = Scene::new();
    // A third before its end is after 20 seconds.
    scene.authority.give(SignedDuration::from_secs(30));
    let server = scene.start();
    let (stopping, whole) = (AtomicBool::new(false), AtomicUsize::new(0));
    let started = Instant::now();
    thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                while !stopping.load(Ordering::SeqCst) {
                    let issuer = scene.authority.issuer();
                    let reply = visit(scene.listen, issuer, HOST, "/nothing/");
                    assert_eq!(reply.unwrap().status, 404);
                    whole.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        while given(&scene.authority) < 4 && started.elapsed() < Duration::from_secs(180) {
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_secs(2));
        stopping.store(true, Ordering::SeqCst);
    });
    let elapsed = started.elapsed();
    println!(
        "{} requests during three renewals in {elapsed:?}",
        whole.into_inner()
    );
    assert!(given(&scene.authority) >= 4, "{elapsed:?}");
    server.kill();
}

/// How many certificates were ordered.
fn given(authority: &AcmeServer) -> usize {
    authority.ordered().len()
}

/// The head of an attacker's request for the picture, as a trusted proxy names them.
fn asks() -> Vec<u8> {
    head(&[
        (":method", "GET"),
        (":scheme", "https"),
        (":path", "/media/picture.jpg"),
        (":authority", HOST),
        ("x-forwarded-for", "198.51.100.1"),
    ])
}

/// The settings with which an attacker opens a connection, what they send at first, and what they send in
/// each round.
struct Attack {
    name: &'static str,
    settings: &'static [(u16, u32)],
    first: Vec<u8>,
    round: fn(u32) -> Vec<u8>,
}

/// Asks for as many answers as a connection may carry, in the first rounds.
fn many_answers(round: u32) -> Vec<u8> {
    if round < 100 {
        frame(kind::HEADERS, 0x5, round * 2 + 1, &asks())
    } else {
        thread::sleep(Duration::from_millis(50));
        Vec::new()
    }
}

/// Every attack of research R15.
fn attacks() -> Vec<Attack> {
    const NOTHING: &[(u16, u32)] = &[];
    const UNREAD: &[(u16, u32)] = &[(4, 0)];
    /// Three pieces of a file, and a byte of the next.
    const IN_PART: &[(u16, u32)] = &[(4, 80 * 1024 + 1)];
    let attack = |name, settings, round| Attack {
        name,
        settings,
        first: Vec::new(),
        round,
    };
    let open = |flags| frame(kind::HEADERS, flags, 1, &asks());
    vec![
        attack("rapid cancelling", NOTHING, |round| {
            let stream = round * 2 + 1;
            let request = frame(kind::HEADERS, 0x5, stream, &asks());
            [request, frame(kind::RST_STREAM, 0, stream, &[0, 0, 0, 8])].concat()
        }),
        attack("made to cancel", UNREAD, |round| {
            let stream = round * 2 + 1;
            let request = frame(kind::HEADERS, 0x5, stream, &asks());
            [request, frame(kind::WINDOW_UPDATE, 0, stream, &[0; 4])].concat()
        }),
        Attack {
            first: open(0x1),
            ..attack("endless headers", NOTHING, |_| {
                frame(kind::CONTINUATION, 0, 1, &head(&[("x-more", "a")])).repeat(50)
            })
        },
        Attack {
            first: open(0x4),
            ..attack("tiny pieces of a body", NOTHING, |_| {
                frame(kind::DATA, 0, 1, b"a").repeat(100)
            })
        },
        attack("pings", NOTHING, |_| {
            frame(kind::PING, 0, 0, &[0; 8]).repeat(100)
        }),
        attack("settings", NOTHING, |_| {
            frame(kind::SETTINGS, 0, 0, &[]).repeat(100)
        }),
        attack("unread answers", UNREAD, many_answers),
        Attack {
            // As much for the whole connection as can be.
            first: frame(kind::WINDOW_UPDATE, 0, 0, &0x7fff_0000_u32.to_be_bytes()),
            ..attack("answers read in part", IN_PART, many_answers)
        },
    ]
}

/// Sets its flag when it goes, also when a test fails, as the threads of a scope are waited for.
struct Stop<'a>(&'a AtomicBool);

impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Carries `attack` out on one connection after another until `stopping`; gives how many there were.
fn carry_out(site: &Encrypted, attack: &Attack, stopping: &AtomicBool) -> u32 {
    let client = site.client("h2");
    let address = site.server.address;
    let mut connections = 0;
    while !stopping.load(Ordering::SeqCst) {
        let opened = Frames::open(address, HOST, &client, attack.settings)
            .and_then(|mut frames| frames.send_all(&attack.first).map(|()| frames));
        let Ok(mut frames) = opened else { continue };
        connections += 1;
        let _ = (0..)
            .take_while(|_| !stopping.load(Ordering::SeqCst))
            .try_for_each(|round| frames.send_all(&(attack.round)(round)));
    }
    connections
}

/// How many attack at once. SC-013 asks for one. They run on the processors of the server and of the
/// others, unlike real ones, so there are more of them only where there are processors for them.
fn attackers() -> usize {
    thread::available_parallelism().map_or(1, |processors| (processors.get() / 4).clamp(1, 4))
}

#[test]
fn no_attack_slows_the_others_or_takes_much_memory() {
    let _measuring = MEASURING.lock();
    let site = Encrypted::new("", 10_000, 10);
    // What fifty visitors take by themselves.
    let _ = fifty_visitors(|visitor| site.http2(visitor));
    for (round, attack) in attacks().into_iter().enumerate() {
        let before = site.memory();
        let stopping = AtomicBool::new(false);
        let (slow, memory, connections) = thread::scope(|scope| {
            let attackers: Vec<_> = (0..attackers())
                .map(|_| scope.spawn(|| carry_out(&site, &attack, &stopping)))
                .collect();
            let stop = Stop(&stopping);
            thread::sleep(Duration::from_secs(1));
            // Others each time, as each has an allowance.
            let slow = fifty_visitors(|visitor| site.http2((round + 1) * 50 + visitor));
            let memory = site.memory();
            drop(stop);
            let connections = attackers
                .into_iter()
                .map(|a| a.join().unwrap())
                .sum::<u32>();
            (slow, memory, connections)
        });
        println!(
            "{}: {slow:?}; from {before} KB to {memory} KB; {connections} connections",
            attack.name
        );
        assert!(
            slow < Duration::from_millis(50) * SLACK,
            "{}: {slow:?}",
            attack.name
        );
        assert!(
            memory < before + MORE,
            "{}: {before} KB, {memory} KB",
            attack.name
        );
    }
}
