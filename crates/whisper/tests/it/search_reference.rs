//! Searching a site of 10,000 posts of 10 KB within the bounds of specs/030-site-search SC-001 to SC-004. Unix
//! only, as `measuring` is.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use testkit::http::{Connection, Reply};

use crate::living::Done;
use crate::measuring::{Asked, Clock, Visitor, fifty, fifty_visitors, over};
use crate::searching::settings;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};
use crate::words::{rank, word};

const POSTS: usize = 10_000;
/// The words of a post, about 10 KB.
const WORDS: usize = 1_600;

/// The site of [`POSTS`] posts, in English.
fn site() -> Site {
    let site = Site::new(ONE);
    site.commit("main", &[("site.toml", settings("en", "").as_bytes())]);
    let mut stream = format!("reset refs/heads/plain\nfrom {}\n\n", site.head("main"));
    stream.push_str(
        "commit refs/heads/plain\ncommitter F <f@example.com> 1790000000 +0000\ndata 1\nc\n",
    );
    let (mut state, mut text) = (1, String::new());
    for index in 0..POSTS {
        text.clear();
        let _ = write!(
            text,
            "+++\ntitle = \"{} {} {index}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
             date = 2026-01-01T00:00:00Z\ntags = [\"t{}\"]\n+++\n",
            word(rank(&mut state)),
            word(rank(&mut state)),
            index % 50
        );
        for at in 1..=WORDS {
            text.push_str(&word(rank(&mut state)));
            text.push_str(if at % 100 == 0 { ".\n\n" } else { " " });
        }
        let _ = write!(
            stream,
            "M 100644 inline content/posts/p{index}.md\ndata {}\n{text}\n",
            text.len()
        );
    }
    let picture = "p".repeat(300_000);
    let _ = write!(
        stream,
        "M 100644 inline media/picture.jpg\ndata 300000\n{picture}\n"
    );
    site.import(&stream);
    site
}

/// The costliest searches that ten words allow, each ten of the most common words.
fn costliest() -> [String; 5] {
    let common: Vec<String> = (0..10).map(word).collect();
    let (one, other) = (common.join("+"), common.join("+%22"));
    [
        one.clone(),
        format!("%22{one}%22"),
        // Ten phrases of one word, and five of two.
        format!("%22{}%22", common.join("%22+%22")),
        format!(
            "%22{}%22",
            common
                .chunks(2)
                .map(|two| two.join("+"))
                .collect::<Vec<_>>()
                .join("%22+%22")
        ),
        // One word, and nine that a result must not have.
        other.replace("+%22", "+-"),
    ]
}

/// How many results are on a page.
fn total(page: &str) -> usize {
    let (_, about) = page.split_once("role=\"status\">").unwrap();
    let (total, _) = about.split_once(" result").unwrap();
    total.parse().unwrap()
}

/// The answer to `visitor` for `words`, and what finds its time.
fn searched<A: FnMut(&str) -> Reply>(visitor: &mut Visitor<A>, words: &str) -> (Reply, Asked) {
    visitor.timed(&format!("/search/?q={words}"))
}

/// One visitor's searches, for one to three words that somebody may look for.
fn visit(mut visitor: Visitor<impl FnMut(&str) -> Reply>, number: usize) -> Vec<Asked> {
    let mut state = 77 + u64::try_from(number).unwrap();
    (0..40)
        .map(|at| {
            let words: Vec<String> = (0..=at % 3).map(|_| word(rank(&mut state))).collect();
            let (reply, asked) = searched(&mut visitor, &words.join("+"));
            assert_eq!(reply.status, 200, "{words:?}");
            asked
        })
        .collect()
}

/// SC-004.
#[test]
fn ten_thousand_posts_are_indexed_for_searches_within_the_bound() {
    let site = site();
    assert_status(&site.pull(&[]), 0);
    let started = Instant::now();
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let built = started.elapsed();
    println!("the index is built in {built:?}");
    assert!(built < Duration::from_mins(1), "{built:?}");
}

#[test]
#[ignore = "its visitors are not on the reference machine, where the others run"]
fn ten_thousand_posts_are_searched_within_the_bounds() {
    let site = site();
    let server = Serving::start(&site, &[]);
    let address = server.address;
    let connect = |visitor| over(Connection::open(address).unwrap(), visitor);
    let clock = Clock::start();
    let mut alone = clock.times(visit(connect(200), 200));
    alone.sort();
    println!(
        "a search alone: {:?} and at most {:?}",
        alone[20], alone[39]
    );
    // SC-001.
    let slow = fifty("searches", |visitor| visit(connect(visitor), visitor));

    // SC-002.
    let clock = Clock::start();
    let mut visitor = connect(100);
    // Nearly every post has the most common words.
    let page = visitor
        .ask(&format!("/search/?q={}", costliest()[0]))
        .text();
    assert!(total(&page) > POSTS * 9 / 10, "{page}");
    let mut asked = Vec::new();
    for words in costliest() {
        for _ in 0..10 {
            let (reply, one) = searched(&mut visitor, &words);
            assert_eq!(reply.status, 200);
            asked.push(one);
        }
    }
    let times = clock.times(asked);
    for ten in times.chunks(10) {
        println!("a costly search within {:?}", ten.iter().max().unwrap());
    }
    let costly = times.into_iter().max().unwrap();

    // SC-003.
    let (stopping, done, refused) = (
        AtomicBool::new(false),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    let beside = thread::scope(|scope| {
        let stop = Done(&stopping);
        for visitor in 0..10 {
            let (stopping, done, refused) = (&stopping, &done, &refused);
            scope.spawn(move || {
                let mut at = 0;
                while !stopping.load(Ordering::SeqCst) {
                    // Each search is from an address of its own, as the limit on requests would help.
                    let mut one = connect(1_000 + visitor * 100_000 + at);
                    let status = searched(&mut one, &costliest()[at % 5]).0.status;
                    let counted = if status == 503 { refused } else { done };
                    counted.fetch_add(1, Ordering::SeqCst);
                    at += 1;
                }
            });
        }
        while done.load(Ordering::SeqCst) < 10 {
            thread::sleep(Duration::from_millis(1));
        }
        let beside = fifty_visitors(connect);
        drop(stop);
        beside
    });
    println!(
        "beside {} costly searches, and {} that were refused",
        done.into_inner(),
        refused.into_inner()
    );
    assert!(slow < Duration::from_millis(50), "{slow:?}");
    assert!(costly < Duration::from_millis(200), "{costly:?}");
    assert!(beside < Duration::from_millis(50), "{beside:?}");
}
