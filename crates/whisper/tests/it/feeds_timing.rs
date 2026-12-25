//! Feeds of a site of 10,000 posts of 10 KB within the bounds of specs/031-feeds SC-001 and SC-002. The
//! bounds of time are the spec's in builds without debug assertions and ten times them otherwise. Unix
//! only, as `serve_timing` is.
#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::Connection;

use crate::extension_load::commit;
use crate::extensions::Shop;
use crate::proposals::{RequestReceived, insert, plugin};
use crate::sdk::{build, fixture};
use crate::sdk_serve::signed;
use crate::serve_timing::{Ask, MEASURING, SLACK, fifty_visitors_of, over, site_with};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};
use crate::theme_timing::install_as;

/// The posts of the site with the largest feeds.
const POSTS: usize = 500;

/// How many times each of 50 readers asks.
const EACH: usize = 40;

/// The time within which 95 % of the answers to 50 readers at once are given, who ask for `feeds` in
/// turn, each as `connect` makes them.
pub fn fifty_readers<A: Ask>(connect: impl Fn(usize) -> A + Sync, feeds: &[String]) -> Duration {
    let mut times: Vec<Duration> = thread::scope(|scope| {
        let readers: Vec<_> = (0..50)
            .map(|reader| {
                let connect = &connect;
                scope.spawn(move || {
                    let mut ask = connect(reader);
                    let times = (0..EACH).map(|at| {
                        let feed = &feeds[(reader + at) % feeds.len()];
                        let started = Instant::now();
                        let reply = ask(feed);
                        let elapsed = started.elapsed();
                        assert_eq!(reply.status, 200, "{feed}");
                        elapsed
                    });
                    times.collect::<Vec<_>>()
                })
            })
            .collect();
        let readers = readers.into_iter();
        readers.flat_map(|one| one.join().unwrap()).collect()
    });
    times.sort();
    let slow = times[times.len() * 95 / 100];
    println!("95 % of {} feeds within {slow:?}", times.len());
    slow
}

/// The time within which 95 % of the pages that others read are answered, while 50 readers ask for
/// `feeds` without a pause.
pub fn beside_feeds<A: Ask>(connect: impl Fn(usize) -> A + Sync, feeds: &[String]) -> Duration {
    let (stopping, done, refused) = (
        AtomicBool::new(false),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    let slow = thread::scope(|scope| {
        for reader in 0..50 {
            let (stopping, done, refused, connect) = (&stopping, &done, &refused, &connect);
            scope.spawn(move || {
                let mut at = 0;
                while !stopping.load(Ordering::SeqCst) {
                    // Each request is from an address of its own, as the limit on requests would help.
                    let mut ask = connect(1_000 + reader * 100_000 + at);
                    let status = ask(&feeds[(reader + at) % feeds.len()]).status;
                    let counted = if status == 503 { refused } else { done };
                    counted.fetch_add(1, Ordering::SeqCst);
                    at += 1;
                }
            });
        }
        while done.load(Ordering::SeqCst) < 50 {
            thread::sleep(Duration::from_millis(1));
        }
        let slow = fifty_visitors_of(POSTS, &connect);
        stopping.store(true, Ordering::SeqCst);
        slow
    });
    println!(
        "beside {} feeds, and {} that were refused",
        done.into_inner(),
        refused.into_inner()
    );
    slow
}

/// The posts of `site_with` have 50 tags, so that some feeds are of terms.
fn feeds() -> [String; 4] {
    [
        "/feed/",
        "/feed/atom/",
        "/tag/t7/feed/",
        "/tag/t33/feed/atom/",
    ]
    .map(str::to_owned)
}

/// The site of `site_with` with the fixture theme that makes every feed of these tests.
fn themed(toml: &str, posts: usize) -> Site {
    let shop = Shop::new();
    build(&shop, &fixture("rust", "theme-feeds"), "package", 0);
    let id = "fixtures/theme-feeds";
    let named = toml.replace("[site]\n", &format!("[site]\ntheme = \"{id}\"\n"));
    let site = site_with(&named, posts, 1);
    let package = signed(&shop.work().join("package"));
    install_as(&site, id, &package, "\"log\", \"read-content\"");
    site
}

/// The server of `site`, a site of [`themed`].
fn serving(site: &Site) -> Serving {
    let server = Serving::start(site, &[]);
    for address in feeds() {
        let feed = server.get(&address).text();
        assert!(feed.contains("<title>Mine: "), "{address}: {feed}");
    }
    server
}

/// The same site, and its server, with a plugin that adds three elements and two texts to each entry, and
/// one to the feed.
fn added_to(toml: &str, posts: usize) -> (Site, Serving) {
    let site = themed(toml, posts);
    let html = |place| {
        insert(
            place,
            r#""html":"<p>Read <a href=\"/about/\">more</a> of us</p>""#,
        )
    };
    let element = |name| insert("entry", &format!(r#""element":"{name}","text":"Boats""#));
    let made = [
        insert("feed", r#""element":"ttl","text":"60""#),
        element("category"),
        element("dc:creator"),
        element("dc:rights"),
        html("entry-text-start"),
        html("entry-text-end"),
    ];
    let made: Vec<_> = made
        .iter()
        .map(|one| (RequestReceived, one.as_str()))
        .collect();
    let id = "fixtures/adds";
    commit(&site, id, &plugin(id, &made));
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"fixtures/theme-feeds\"]\n\
         capabilities = [\"log\", \"read-content\"]\n\n[grants.\"{id}\"]\n\
         capabilities = [\"log\", \"observe-requests\", \"propose-responses\"]\n"
    );
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let server = serving(&site);
    for address in feeds() {
        let feed = server.get(&address).text();
        let entries = feed.matches("<item>").count() + feed.matches("<entry>").count();
        assert_ne!(entries, 0);
        assert_eq!(
            feed.matches("<dc:rights").count(),
            entries,
            "{address}: {feed}"
        );
        assert_eq!(feed.matches("of us").count(), 2 * entries);
    }
    (site, server)
}

/// SC-001 with a theme that makes the feeds, and a plugin that adds to each entry.
#[test]
fn feeds_that_a_plugin_adds_to_are_answered_within_the_bound() {
    let _measuring = MEASURING.lock();
    let (_site, server) = added_to(&site_toml(ONE), 10_000);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = fifty_readers(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// SC-002 with a theme that makes the feeds, and a plugin that adds to each entry.
#[test]
fn the_largest_feeds_that_a_plugin_adds_to_take_nothing_from_who_reads_pages() {
    let _measuring = MEASURING.lock();
    let (_site, server) = added_to(&(site_toml(ONE) + "\n[feeds]\nentries = 100\n"), POSTS);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = beside_feeds(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// SC-001 with a theme that makes the feeds.
#[test]
fn feeds_of_a_theme_of_ten_thousand_posts_are_answered_within_the_bound() {
    let _measuring = MEASURING.lock();
    let site = themed(&site_toml(ONE), 10_000);
    let server = serving(&site);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = fifty_readers(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// SC-002 with a theme that makes the feeds.
#[test]
fn the_largest_feeds_of_a_theme_take_nothing_from_who_reads_pages() {
    let _measuring = MEASURING.lock();
    let site = themed(&(site_toml(ONE) + "\n[feeds]\nentries = 100\n"), POSTS);
    let server = serving(&site);
    assert!(server.get("/feed/").body.len() > 1_000_000);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = beside_feeds(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// SC-001.
#[test]
fn feeds_of_ten_thousand_posts_are_answered_within_the_bound() {
    let _measuring = MEASURING.lock();
    let site = site_with(&site_toml(ONE), 10_000, 1);
    let server = Serving::start(&site, &[]);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = fifty_readers(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// SC-002: the largest feed has 100 whole texts of 10 KB, however many posts there are besides.
#[test]
fn the_largest_feeds_take_nothing_from_who_reads_pages() {
    let _measuring = MEASURING.lock();
    let toml = site_toml(ONE) + "\n[feeds]\nentries = 100\n";
    let site = site_with(&toml, POSTS, 1);
    let server = Serving::start(&site, &[]);
    assert!(server.get("/feed/").body.len() > 1_000_000);
    let connect = |visitor| over(Connection::open(server.address).unwrap(), visitor);
    let slow = beside_feeds(connect, &feeds());
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
}

/// Items with parents are not listed by date, so that all are read (specs/031-feeds research R2): with 10,000
/// of them, this took ten times as long, 72 ms.
#[test]
fn a_feed_of_a_thousand_items_with_parents_is_answered() {
    let _measuring = MEASURING.lock();
    let site = Site::new(ONE);
    let toml = site_toml(ONE) + "\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n";
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let mut stream = format!(
        "reset refs/heads/plain\nfrom {}\n\ncommit refs/heads/plain\n\
         committer F <f@example.com> 1790000000 +0000\ndata 1\nc\n",
        site.head("main")
    );
    let body = "A line of the body of a page, long enough to give it some weight.\n".repeat(150);
    for index in 0..1_000 {
        let parent = if index % 100 == 0 {
            String::new()
        } else {
            format!("parent = \"p{}\"\n", index - index % 100)
        };
        let text = format!(
            "+++\ntitle = \"P{index}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
             date = 2026-01-{:02}T00:00:00Z\n{parent}+++\n{body}",
            1 + index % 28
        );
        let _ = write!(
            stream,
            "M 100644 inline content/docs/p{index}.md\ndata {}\n{text}\n",
            text.len()
        );
    }
    site.import(&stream);
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    let mut times: Vec<_> = (0..20)
        .map(|_| {
            let started = Instant::now();
            assert_eq!(server.get("/docs/feed/").status, 200);
            started.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "a feed of items with parents: {:?}, at most {:?}",
        times[10], times[19]
    );
    assert!(times[19] < Duration::from_millis(50) * SLACK, "{times:?}");
}
