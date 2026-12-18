//! Rebuilding and reading the index are quick (specs/010-content-index SC-001, SC-002), and so is
//! the first page of the latest posts (specs/011-publishing-states SC-003), through
//! `whisper rebuild-index` and the index it builds. The bounds are the spec's in builds without debug assertions and ten
//! times them otherwise.

use crate::site_repository;

use std::time::{Duration, Instant};

use adapter_index::RedbIndex;
use application::index::{ContentIndex, IndexStore};
use application::visibility::Visitors;
use domain::content::{ContentId, ContentKind, ContentPath, Slug};
use site_repository::{ONE, Site, assert_status};

/// How much slower a build with debug assertions may be.
const SLACK: u32 = if cfg!(debug_assertions) { 10 } else { 1 };

/// The posts of the site.
const POSTS: usize = 10_000;

/// The size of each post.
const SIZE: usize = 10 * 1024;

/// How many items are looked up.
const LOOKUPS: usize = 1_000;

/// A post of [`SIZE`] bytes: a sixth of them drafts, a sixth scheduled in 2027, and the rest
/// published in 2026; every fiftieth is sticky.
fn post(index: usize) -> Vec<u8> {
    let (status, year) = match index % 6 {
        0 => ("draft", 2026),
        1 => ("scheduled", 2027),
        _ => ("published", 2026),
    };
    let sticky = index.is_multiple_of(50);
    let mut text = format!(
        "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"{status}\"\n\
         date = {year}-{:02}-{:02}T09:30:00\nsticky = {sticky}\n+++\n",
        1 + index % 12,
        1 + index % 28
    );
    let line = "Some text of the body, which is never parsed as front matter.\n";
    while text.len() + line.len() <= SIZE {
        text.push_str(line);
    }
    text.push_str(&"x".repeat(SIZE - text.len()));
    text.into_bytes()
}

#[test]
fn ten_thousand_posts_are_rebuilt_and_looked_up_within_the_bounds() {
    let site = Site::new(ONE);
    let files: Vec<(String, Vec<u8>)> = (0..POSTS)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 100),
                post(index),
            )
        })
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
    let output = site.whisper(&["rebuild-index", "--format", "json"], &[], None);
    assert_status(&output, 0);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["posts"].as_u64(), Some(10_000));
    let seconds = report["seconds"].as_f64().unwrap();
    assert!(
        seconds < f64::from(60 * SLACK),
        "rebuilding {POSTS} posts took {seconds} s"
    );
    let index = RedbIndex::new(site.work.join("site").join("index"))
        .open()
        .unwrap();
    let bound = Duration::from_millis(10) * SLACK;
    for at in (0..POSTS).step_by(POSTS / LOOKUPS) {
        let path = ContentPath::new(&format!("{}/p{at}", at % 100)).unwrap();
        let id = ContentId::new(ContentKind::Post, path);
        let started = Instant::now();
        let found = index.get(&id).unwrap();
        let elapsed = started.elapsed();
        assert!(found.is_some());
        assert!(elapsed < bound, "looking up {id:?} took {elapsed:?}");
        let slug = Slug::new(format!("p{at}")).unwrap();
        let started = Instant::now();
        let found = index.post_by_slug(&slug).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(found.map(|item| item.item.id()), Some(id));
        assert!(elapsed < bound, "looking up {slug:?} took {elapsed:?}");
    }
    // The first page of the latest posts at the end of 2026, past every published post and
    // before every scheduled one, and a few later pages.
    let moment = "2026-12-31T00:00:00Z".parse().unwrap();
    let visitors = Visitors::new(&index, moment);
    for offset in [0, 20, 100, 1_000] {
        let started = Instant::now();
        let page = visitors.latest_posts(offset, 20).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(page.len(), 20);
        assert!(
            elapsed < bound,
            "listing 20 latest posts from {offset} took {elapsed:?}"
        );
    }
}
