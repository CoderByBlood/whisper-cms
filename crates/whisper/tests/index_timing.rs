//! Rebuilding and reading the index are quick (SC-001, SC-002), through `whisper rebuild-index`
//! and the index it builds. The bounds are the spec's in builds without debug assertions and ten
//! times them otherwise.

#[path = "support/process.rs"]
#[expect(
    dead_code,
    reason = "these tests run whisper with their own environment, not `run`"
)]
mod process;

#[path = "support/site_repository.rs"]
#[expect(dead_code, reason = "these tests use only part of the fixture")]
mod site_repository;

use std::time::{Duration, Instant};

use adapter_index::RedbIndex;
use application::index::{ContentIndex, IndexStore};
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

/// A post of [`SIZE`] bytes.
fn post(index: usize) -> Vec<u8> {
    let mut text = format!(
        "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
         date = 2026-{:02}-{:02}T09:30:00\n+++\n",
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
}
