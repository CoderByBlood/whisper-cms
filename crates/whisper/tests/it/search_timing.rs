//! Searching a site of 10,000 posts of 10 KB within the bounds of specs/030-site-search SC-001 to SC-004.
//! The bounds of time are the spec's in builds without debug assertions and ten times them otherwise.
//! Unix only, as `serve_timing` is.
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

use crate::searching::settings;
use crate::serve_timing::{Ask, MEASURING, SLACK, fifty_visitors, over};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

const POSTS: usize = 10_000;
/// The words of a post, about 10 KB.
const WORDS: usize = 1_600;
/// How many words there are in all.
const VOCABULARY: f64 = 40_000.0;

/// The word that is the `rank`th most common, from 0, of two syllables or more.
fn word(rank: usize) -> String {
    const SYLLABLES: [&str; 40] = [
        "ba", "ce", "di", "fo", "gu", "ha", "je", "ki", "lo", "mu", "na", "pe", "ri", "so", "tu",
        "va", "we", "xi", "yo", "zu", "bra", "cle", "dri", "flo", "gru", "sha", "che", "spi",
        "sto", "tru", "lan", "ren", "min", "son", "tur", "kal", "mer", "vin", "pol", "sud",
    ];
    let mut rest = rank + SYLLABLES.len();
    let mut word = String::new();
    while rest > 0 {
        word.push_str(SYLLABLES[rest % SYLLABLES.len()]);
        rest /= SYLLABLES.len();
    }
    word
}

/// The next of a row of ranks that are as unevenly spread as words are in a text: each is about as many
/// times rarer as its number says.
fn rank(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let part = f64::from(u32::try_from(*state >> 32).unwrap()) / f64::from(u32::MAX);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is from 1 to the size of the vocabulary"
    )]
    let rank = VOCABULARY.powf(part) as usize;
    rank - 1
}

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

/// How long `ask` takes for `words`, and the status.
fn searched(ask: &mut impl Ask, words: &str) -> (Duration, u16) {
    let target = format!("/search/?q={words}");
    let started = Instant::now();
    let status = ask(&target).status;
    (started.elapsed(), status)
}

/// One visitor's searches, for one to three words that somebody may look for.
fn visit(mut ask: impl Ask, visitor: usize) -> Vec<Duration> {
    let mut state = 77 + u64::try_from(visitor).unwrap();
    (0..40)
        .map(|at| {
            let words: Vec<String> = (0..=at % 3).map(|_| word(rank(&mut state))).collect();
            let (elapsed, status) = searched(&mut ask, &words.join("+"));
            assert_eq!(status, 200, "{words:?}");
            elapsed
        })
        .collect()
}

#[test]
fn ten_thousand_posts_are_searched_within_the_bounds() {
    let _measuring = MEASURING.lock();
    let site = site();
    assert_status(&site.pull(&[]), 0);
    // SC-004.
    let started = Instant::now();
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let built = started.elapsed();
    println!("the index is built in {built:?}");
    assert!(built < Duration::from_mins(1) * SLACK, "{built:?}");

    let server = Serving::start(&site, &[]);
    let address = server.address;
    let connect = |visitor| over(Connection::open(address).unwrap(), visitor);
    let mut alone = visit(connect(200), 200);
    alone.sort();
    println!(
        "a search alone: {:?} and at most {:?}",
        alone[20], alone[39]
    );
    // SC-001.
    let mut times: Vec<Duration> = thread::scope(|scope| {
        let visitors: Vec<_> = (0..50)
            .map(|visitor| scope.spawn(move || visit(connect(visitor), visitor)))
            .collect();
        let visitors = visitors.into_iter();
        visitors.flat_map(|one| one.join().unwrap()).collect()
    });
    times.sort();
    let slow = times[times.len() * 95 / 100];
    println!("95 % of {} searches within {slow:?}", times.len());

    // SC-002.
    let mut ask = connect(100);
    // Nearly every post has the most common words.
    let page = ask(&format!("/search/?q={}", costliest()[0])).text();
    assert!(total(&page) > POSTS * 9 / 10, "{page}");
    let mut costly = Duration::ZERO;
    for words in costliest() {
        let took = (0..10).map(|_| searched(&mut ask, &words));
        let took = took
            .inspect(|(_, status)| assert_eq!(*status, 200))
            .map(|(time, _)| time);
        let most = took.max().unwrap();
        println!("a costly search within {most:?}");
        costly = costly.max(most);
    }

    // SC-003.
    let (stopping, done, refused) = (
        AtomicBool::new(false),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    let beside = thread::scope(|scope| {
        for visitor in 0..10 {
            let (stopping, done, refused) = (&stopping, &done, &refused);
            scope.spawn(move || {
                let mut at = 0;
                while !stopping.load(Ordering::SeqCst) {
                    // Each search is from an address of its own, as the limit on requests would help.
                    let mut ask = connect(1_000 + visitor * 100_000 + at);
                    let (_, status) = searched(&mut ask, &costliest()[at % 5]);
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
        stopping.store(true, Ordering::SeqCst);
        beside
    });
    println!(
        "beside {} costly searches, and {} that were refused",
        done.into_inner(),
        refused.into_inner()
    );
    assert!(slow < Duration::from_millis(50) * SLACK, "{slow:?}");
    assert!(costly < Duration::from_millis(200) * SLACK, "{costly:?}");
    assert!(beside < Duration::from_millis(50) * SLACK, "{beside:?}");
}
