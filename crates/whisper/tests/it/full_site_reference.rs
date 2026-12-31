//! One complete site under the load that the reference machine has to bear (docs/features.md, feature 117). The site is
//! on that machine and its visitors are on the computer that runs the test, so that neither takes time from the other.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead as _, BufReader, Read as _};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs as _};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rustls::ClientConfig;
use testkit::certificates::trusting;
use testkit::http::Connection;

use crate::full_site::{EXTENSIONS, HOST, POSTS, full_site};
use crate::measuring::{address, p95};
use crate::process::text;
use crate::serving::Serving;
use crate::wire::answers;
use crate::words::{rank, word};

/// How many requests come in a second.
const RATE: u32 = 600;
/// For how many seconds.
const SECONDS: u32 = 10;
/// How many connections they come over.
const CONNECTIONS: u32 = 400;
/// For how many seconds they are opened, one after another.
const OPENING: u32 = 3;
/// Where the site is served, as `reference-machine.sh` has it.
const PORT: u16 = 8443;

/// What the visitors ask for, and how many of 100 requests are for it.
const ASKED: [(&str, u64); 10] = [
    ("post", 40),
    ("picture", 25),
    ("tag", 10),
    ("front page", 5),
    ("search", 5),
    ("feed", 5),
    ("nothing", 4),
    ("older posts", 3),
    ("month", 2),
    ("sitemap", 1),
];

/// The site, on the reference machine: nothing by itself.
#[test]
#[ignore = "the test below runs it on the reference machine"]
fn the_site_is_served_until_the_visitors_are_done() {
    let [visitor, listen] =
        ["FULL_SITE_FOR", "FULL_SITE_AT"].map(|name| std::env::var(name).unwrap());
    let (site, authority) = full_site(&visitor);
    let server = Serving::at(&site, &listen, &[]);
    let loaded = server.report["extensions"]["loaded"].as_array().unwrap();
    assert_eq!(loaded.len(), EXTENSIONS, "{loaded:?}");
    println!("SERVING {}", serde_json::Value::from(authority));
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
    let log = server.log();
    assert!(
        !log.contains("an invocation of an extension failed"),
        "{log}"
    );
}

/// The reference machine, reached over SSH.
struct Machine {
    name: String,
    /// The address of this computer, as the machine sees it.
    visitor: String,
}

impl Machine {
    /// Has the machine do `what` of `reference-machine.sh`.
    fn command(name: &str, what: &str) -> Command {
        let script = include_str!("../reference-machine.sh");
        let mut command = Command::new("ssh");
        command
            .args(["-o", "BatchMode=yes", "-o", "ServerAliveInterval=15", name])
            .arg(format!("set -- {what}\n{script}"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        command
    }

    /// The machine `name`, whose port is open for this computer until this is dropped.
    fn open(name: String) -> Self {
        let told = Self::command(&name, "address").output().unwrap();
        let machine = Self {
            visitor: text(&told.stdout).trim().to_owned(),
            name,
        };
        assert!(machine.done(&format!("open {}", machine.visitor)));
        machine
    }

    fn done(&self, what: &str) -> bool {
        let output = Self::command(&self.name, what).output();
        output.is_ok_and(|output| output.status.success())
    }

    fn start(&self, what: &str) -> Child {
        let mut command = Self::command(&self.name, what);
        command.stdin(Stdio::piped()).spawn().unwrap()
    }

    /// Where the site is served.
    fn site(&self) -> SocketAddr {
        let host = self.name.rsplit('@').next().unwrap();
        let mut all = (host, PORT).to_socket_addrs().unwrap();
        all.find(SocketAddr::is_ipv4).unwrap()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let closed = self.done(&format!("close {}", self.visitor));
        println!("the port is closed: {closed}");
    }
}

/// A request for `kind`, and the status that its answer has.
fn request(kind: &str, state: &mut u64) -> (String, u16) {
    let mut one_of = |count: usize| {
        rank(state);
        usize::try_from(*state >> 32).unwrap() % count
    };
    let (post, tag, format) = (one_of(POSTS), one_of(50), one_of(4));
    let target = match kind {
        "post" => format!("/2026/01/01/p{post}/"),
        "picture" => "/media/picture.jpg".to_owned(),
        "tag" => format!("/tag/t{tag}/"),
        "front page" => "/?utm_source=news&utm_medium=mail".to_owned(),
        "search" => {
            let words: Vec<_> = (0..=post % 3).map(|_| word(rank(state))).collect();
            format!("/search/?q={}", words.join("+"))
        }
        "feed" => match format {
            0 => "/feed/".to_owned(),
            1 => "/feed/atom/".to_owned(),
            2 => format!("/tag/t{tag}/feed/"),
            _ => format!("/tag/t{tag}/feed/atom/"),
        },
        "nothing" => return (format!("/2026/01/01/nothing-{post}/"), 404),
        "older posts" => format!("/page/{}/", 2 + post % 200),
        "month" => "/2026/01/".to_owned(),
        _ => "/sitemap.xml".to_owned(),
    };
    (target, 200)
}

/// The head of a request for `target`, from the address `from`, as the browser of `visitor` writes it.
fn head(target: &str, from: Ipv4Addr, visitor: u32) -> String {
    let language = ["en-US,en;q=0.9", "de-DE,de;q=0.9,en;q=0.5", "fr;q=0.9"];
    let language = language.iter().cycle().nth(visitor as usize).unwrap();
    // Half of them are on the site already.
    let before = ["https://search.example/", "https://example.com/"];
    let before = before.iter().cycle().nth(visitor as usize).unwrap();
    format!(
        "GET {target} HTTP/1.1\r\nHost: {HOST}\r\nX-Forwarded-For: {from}\r\n\
         User-Agent: Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0\r\n\
         Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8\r\n\
         Accept-Language: {language}\r\nReferer: {before}\r\n\r\n"
    )
}

/// Asserts that every plugin still does its part: a load is easier if one is not heard any more.
fn all_take_part(at: SocketAddr, client: &Arc<ClientConfig>) {
    let mut connection = Connection::encrypted(at, HOST, client).unwrap();
    let mut page = |target| {
        let from = Ipv4Addr::new(192, 0, 2, 1);
        connection.send(&head(target, from, 0)).unwrap();
        connection.answer().unwrap().text()
    };
    let (post, feed) = (page("/2026/01/01/p1/"), page("/feed/"));
    for part in [
        "https://stats.example/js/visits.js",
        "https://ads.example/tag/tag.js",
        "<h2>10 comments</h2>",
        "<h2>More like this</h2>",
        "og:description",
        "<p>Welcome!</p>",
        "<li>Time: 25</li>",
        "id=\"mode\"",
    ] {
        assert!(post.contains(part), "{part}: {post}");
    }
    assert!(feed.contains(">10 comments<"), "{feed}");
}

/// What one visitor asked for over the connection from a port, in order.
type Sent = (u16, Vec<&'static str>);

/// Asks from `begin` on, at moments that do not depend on how soon answers come.
fn visit(at: SocketAddr, client: &Arc<ClientConfig>, visitor: u32, begin: Instant) -> Sent {
    let mine = begin + Duration::from_secs(1) / RATE * visitor;
    let opening = Duration::from_secs(OPENING.into());
    let open = begin.checked_sub(opening).unwrap() + opening / CONNECTIONS * visitor;
    thread::sleep(open.saturating_duration_since(Instant::now()));
    let mut connection = Connection::encrypted(at, HOST, client).unwrap();
    let port = connection.local().unwrap().port();
    let (mut state, mut sent) = (1 + u64::from(visitor) * 7919, Vec::new());
    for round in 0..RATE * SECONDS / CONNECTIONS {
        rank(&mut state);
        let mut left = (state >> 32) % 100;
        let mut kinds = ASKED.iter();
        let kind = kinds.find_map(|(kind, part)| {
            let found = left < *part;
            left = left.saturating_sub(*part);
            found.then_some(*kind)
        });
        let (target, status) = request(kind.unwrap(), &mut state);
        // Each from an address of its own, as the server limits how much one visitor asks.
        let from = address(usize::try_from(visitor * 1_000 + round).unwrap());
        let moment = mine + Duration::from_secs(1) * CONNECTIONS / RATE * round;
        thread::sleep(moment.saturating_duration_since(Instant::now()));
        connection.send(&head(&target, from, visitor)).unwrap();
        sent.push(kind.unwrap());
        assert_eq!(connection.answer().unwrap().status, status, "{target}");
    }
    (port, sent)
}

/// The output of `child`, once it has ended.
fn told(child: Child) -> Vec<u8> {
    child.wait_with_output().unwrap().stdout
}

/// `REFERENCE_MACHINE` is who the machine lets in with SSH, such as `root@` and its address.
#[test]
#[ignore = "it needs the reference machine, and is run by its name"]
fn a_complete_site_answers_six_hundred_requests_a_second() {
    let machine = Machine::open(std::env::var("REFERENCE_MACHINE").unwrap());
    let mut site = machine.start(&format!("site {}", machine.visitor));
    let mut lines = BufReader::new(site.stdout.take().unwrap()).lines();
    let ready = lines.find_map(|line| {
        line.unwrap()
            .split_once("SERVING ")
            .map(|(_, pem)| pem.to_owned())
    });
    let authority: String = serde_json::from_str(&ready.unwrap()).unwrap();
    let client = trusting(&authority, rustls::ALL_VERSIONS, &["http/1.1"]).unwrap();

    let packets = machine.start(&format!("packets {}", OPENING + SECONDS + 6));
    let packets = thread::spawn(move || told(packets));
    thread::sleep(Duration::from_secs(2));
    let begin = Instant::now() + Duration::from_secs(OPENING.into());
    let (sent, used, took) = thread::scope(|scope| {
        let (at, client) = (machine.site(), &client);
        let visitors: Vec<_> = (0..CONNECTIONS)
            .map(|visitor| scope.spawn(move || visit(at, client, visitor, begin)))
            .collect();
        thread::sleep(begin.saturating_duration_since(Instant::now()));
        let used = machine.start(&format!("use {}", SECONDS - 1));
        let sent: HashMap<_, _> = visitors
            .into_iter()
            .map(|one| one.join().unwrap())
            .collect();
        (sent, text(&told(used)), begin.elapsed())
    });
    let answered = answers(&packets.join().unwrap(), PORT);

    let mut kinds = BTreeMap::<&str, Vec<Duration>>::new();
    for one in &answered {
        let kind = sent.get(&one.port).and_then(|sent| sent.get(one.before));
        kinds.entry(kind.unwrap()).or_default().push(one.time);
    }
    print!("{used}");
    for (kind, times) in kinds {
        println!(
            "95 % of {} answers to {kind} begin within {:?}",
            times.len(),
            p95(times)
        );
    }
    let slow = p95(answered.iter().map(|one| one.time).collect());
    println!(
        "95 % of {} answers begin within {slow:?}; all took {took:?}",
        answered.len()
    );
    all_take_part(machine.site(), &client);
    drop(site.stdin.take());
    assert!(site.wait().unwrap().success(), "the site failed");
    assert_eq!(answered.len(), usize::try_from(RATE * SECONDS).unwrap());
    assert!(slow < Duration::from_millis(50), "{slow:?}");
    // Otherwise there were fewer requests in a second than there should be.
    assert!(
        took < Duration::from_secs(1 + u64::from(SECONDS)),
        "{took:?}"
    );
}
