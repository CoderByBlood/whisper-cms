//! One complete site under the load that the reference machine has to bear (docs/features.md, feature 117). The site is
//! on that machine and its visitors are on the computer that runs the test, so that neither takes time from the other.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rustls::ClientConfig;
use testkit::certificates::trusting;
use testkit::http::{Beginning, Connection};

use crate::full_site::{HOST, POSTS};
use crate::machine::{Capture, Machine};
use crate::measuring::{address, p95};
use crate::process::text;
use crate::words::{rank, word};

/// How many requests come in a second.
const RATE: u32 = 600;
/// For how many seconds.
const SECONDS: u32 = 10;
/// How many connections they come over.
const CONNECTIONS: u32 = 400;
/// For how many seconds they are opened, one after another.
const OPENING: u32 = 3;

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

/// What one visitor asked for over the connection with a beginning, in order.
type Sent = (Beginning, Vec<&'static str>);

/// Asks from `begin` on, at moments that do not depend on how soon answers come.
fn visit(at: SocketAddr, client: &Arc<ClientConfig>, visitor: u32, begin: Instant) -> Sent {
    let mine = begin + Duration::from_secs(1) / RATE * visitor;
    let opening = Duration::from_secs(OPENING.into());
    let open = begin.checked_sub(opening).unwrap() + opening / CONNECTIONS * visitor;
    thread::sleep(open.saturating_duration_since(Instant::now()));
    let mut connection = Connection::encrypted(at, HOST, client).unwrap();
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
    (connection.beginning(), sent)
}

#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn a_complete_site_answers_six_hundred_requests_a_second() {
    let machine = Machine::reference().expect("the site is on the reference machine");
    let mut site = machine.start(&format!(
        "run on_the_machine::the_site_is_served_until_the_visitors_are_done {}",
        machine.visitor
    ));
    let mut lines = BufReader::new(site.stdout.take().unwrap()).lines();
    let ready = lines.find_map(|line| {
        line.unwrap()
            .split_once("SERVING ")
            .map(|(_, pem)| pem.to_owned())
    });
    let authority: String = serde_json::from_str(&ready.unwrap()).unwrap();
    let client = trusting(&authority, rustls::ALL_VERSIONS, &["http/1.1"]).unwrap();

    let capture = Capture::start().unwrap();
    let begin = Instant::now() + Duration::from_secs(OPENING.into());
    let (sent, used, took) = thread::scope(|scope| {
        let (at, client) = (machine.site(), &client);
        let visitors: Vec<_> = (0..CONNECTIONS)
            .map(|visitor| scope.spawn(move || visit(at, client, visitor, begin)))
            .collect();
        thread::sleep(begin.saturating_duration_since(Instant::now()));
        let used = machine.start(&format!("use {}", SECONDS - 1));
        let sent: Vec<_> = visitors
            .into_iter()
            .map(|one| one.join().unwrap())
            .collect();
        (
            sent,
            text(&used.wait_with_output().unwrap().stdout),
            begin.elapsed(),
        )
    });
    let answered = capture.answered();

    let mut kinds = BTreeMap::<&str, Vec<Duration>>::new();
    for one in &answered {
        let mut all = sent.iter();
        let sent = all.find(|(beginning, _)| beginning.bytes().starts_with(&one.beginning));
        let kind = sent.and_then(|(_, sent)| sent.get(one.before));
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
