//! Sites over HTTPS, who asks them, and who attacks them.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use rustls::ClientConfig;
use testkit::certificates::TestAuthority;
use testkit::http::{Connection, Reply};
use testkit::http2::{Frames, Http2, Windows, frame, head, kind};

use crate::living::Done;
use crate::measuring::{BROWSER, Visitor, address, memory, over, site_with};
use crate::serve_https::BASE;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

pub const HOST: &str = "example.com";

/// A site over HTTPS with its own certificate, and who trusts it.
pub struct Encrypted {
    _site: Site,
    pub server: Serving,
    authority: TestAuthority,
}

impl Encrypted {
    pub fn new(settings: &str, posts: usize, commits: usize) -> Self {
        let toml = site_toml(ONE).replace("http://localhost:8080/", BASE) + settings;
        let site = site_with(&toml, posts, commits);
        let authority = TestAuthority::new().unwrap();
        site.certificate("site", &authority.valid(&[HOST]).unwrap());
        site.server_settings("[server.certificate]\nchain = \"site.pem\"\nkey = \"site.key\"\n");
        // What building the index takes is not counted.
        Serving::start(&site, &[]).kill();
        Self {
            server: Serving::start(&site, &[]),
            _site: site,
            authority,
        }
    }

    pub fn client(&self, protocol: &str) -> Arc<ClientConfig> {
        self.authority
            .client(rustls::ALL_VERSIONS, &[protocol])
            .unwrap()
    }

    /// How `visitor` asks with HTTP/1.1.
    pub fn http1(&self, visitor: usize) -> Visitor<impl FnMut(&str) -> Reply + use<>> {
        let client = self.client("http/1.1");
        let connection = Connection::encrypted(self.server.address, HOST, &client).unwrap();
        over(connection, visitor)
    }

    /// How `visitor` asks with HTTP/2.
    pub fn http2(&self, visitor: usize) -> Visitor<impl FnMut(&str) -> Reply + use<>> {
        let browser = Http2::open(
            self.server.address,
            HOST,
            &self.client("h2"),
            Windows::BROWSER,
        )
        .unwrap();
        let mut asked = 0;
        Visitor::new(browser.local().port(), move |target: &str| {
            asked += 1;
            // Not the same twice: this protocol sends in a few bytes what it sent before, and such a request would not
            // be known by its length.
            let browser_says = format!("{BROWSER} {asked}");
            let from = address(visitor).to_string();
            let address = format!("https://{HOST}{target}");
            let headers = [
                ("x-forwarded-for", from.as_str()),
                ("user-agent", browser_says.as_str()),
            ];
            browser.ask("GET", &address, &headers).unwrap()
        })
    }

    /// The server's memory in kilobytes.
    pub fn memory(&self) -> u64 {
        memory(self.server.child.id())
    }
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
pub struct Attack {
    pub name: &'static str,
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
pub fn attacks() -> Vec<Attack> {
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

/// What `measure` gives while `attack` is carried out on `site`, and on how many connections it was.
pub fn during<T>(site: &Encrypted, attack: &Attack, measure: impl FnOnce() -> T) -> (T, u32) {
    let stopping = AtomicBool::new(false);
    thread::scope(|scope| {
        let attackers: Vec<_> = (0..attackers())
            .map(|_| scope.spawn(|| carry_out(site, attack, &stopping)))
            .collect();
        let stop = Done(&stopping);
        thread::sleep(Duration::from_secs(1));
        let measured = measure();
        drop(stop);
        let connections = attackers.into_iter().map(|one| one.join().unwrap());
        (measured, connections.sum())
    })
}
