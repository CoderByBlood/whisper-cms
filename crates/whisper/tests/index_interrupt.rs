//! An interrupted rebuild leaves a usable index (research R11; FR-005, SC-004): `whisper
//! rebuild-index` is killed at points spread over a rebuild, and each time the index opens and
//! answers as the old build or the new one, never anything in between.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/process.rs"]
#[expect(
    dead_code,
    reason = "these tests run whisper with their own environment, not `run`"
)]
mod process;

#[path = "support/site_repository.rs"]
#[expect(dead_code, reason = "these tests use only part of the fixture")]
mod site_repository;

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use adapter_index::{INDEX_FILE, RedbIndex};
use application::index::{IndexSnapshot, IndexStore, snapshot};
use process::command;
use site_repository::{KEY, ONE, Site, assert_status};

/// How many posts the new commit holds: enough that a rebuild takes a while to kill.
const POSTS: usize = 1_500;

/// How many points of a rebuild to kill it at.
const POINTS: u32 = 12;

fn post(index: usize) -> Vec<u8> {
    let body =
        "A line of the body of a post, long enough to give the file some weight.\n".repeat(20);
    format!(
        "+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17\n+++\n{body}"
    )
    .into_bytes()
}

fn commit(site: &Site, posts: usize) {
    let files: Vec<(String, Vec<u8>)> = (0..posts)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 10),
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
}

fn file(site: &Site) -> PathBuf {
    site.work.join("site").join("index").join(INDEX_FILE)
}

fn snapshot_of(site: &Site) -> IndexSnapshot {
    let index = RedbIndex::new(site.work.join("site").join("index"));
    snapshot(&index.open().unwrap()).unwrap()
}

/// Starts `whisper rebuild-index` as `Site::whisper` runs it, without waiting for it.
fn start(site: &Site) -> Child {
    let home = site.work.join("home").display().to_string();
    let global = site.work.join("hostile-gitconfig").display().to_string();
    let env = [
        ("HOME", home.as_str()),
        ("GIT_CONFIG_GLOBAL", global.as_str()),
        ("WHISPER_SECRETS_KEY", KEY),
    ];
    command(&["rebuild-index", "--settings", "settings.toml"], &env)
        .current_dir(&site.work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_rebuild_killed_at_any_point_leaves_the_old_index_or_the_new() {
    let site = Site::new(ONE);
    commit(&site, 10);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let old = snapshot_of(&site);
    let old_file = fs::read(file(&site)).unwrap();
    commit(&site, POSTS);
    let started = Instant::now();
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let whole = started.elapsed();
    let new = snapshot_of(&site);
    assert_ne!(old, new);
    let mut seen = (0, 0);
    for point in 0..=POINTS {
        fs::write(file(&site), &old_file).unwrap();
        let mut child = start(&site);
        thread::sleep(whole * point / POINTS);
        let _ = child.kill();
        let _ = child.wait().unwrap();
        let found = snapshot_of(&site);
        if found == old {
            seen.0 += 1;
        } else {
            assert_eq!(found, new, "killed after {:?}", whole * point / POINTS);
            seen.1 += 1;
        }
    }
    // Killed at once, the rebuild has not committed; let run to the end, it has.
    assert!(seen.0 > 0, "{seen:?}");
    assert_eq!(seen.0 + seen.1, POINTS + 1);
    assert!(whole > Duration::ZERO);
}
