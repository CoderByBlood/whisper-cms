//! Several processes and one index: readers beside rebuilds, a second rebuild, and one that is killed
//! (specs/030-site-search research R15).

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use adapter_index::SiteIndex;
use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexStore, snapshot};
use domain::content::ContentTypes;
use domain::repository::CommitId;

use crate::files::{build, built};

/// The variable that makes [`the_other_process`] rebuild the index at its value.
const FOLDER: &str = "WHISPER_INDEX_FOLDER";

/// The build record of the commit `number`: all that differs between the rebuilds of these tests.
fn numbered(number: u8) -> IndexBuild {
    IndexBuild {
        commit: CommitId::from_bytes([number; 20]),
        ..build(INDEX_SCHEMA_VERSION)
    }
}

/// Another process that rebuilds the index in `folder` until it is killed, once it has said that it
/// began.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn rebuilding(folder: &Path) -> Child {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "processes::the_other_process", "--nocapture"])
        .env(FOLDER, folder)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    assert!(output.lines().any(|line| line.unwrap().contains("began")));
    child
}

/// The child of the other tests: run alone, it does nothing.
#[test]
fn the_other_process() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        let index = SiteIndex::new(Path::new(&folder).to_path_buf());
        println!("began");
        for number in (1..=u8::MAX).cycle() {
            built(&index, &numbered(number)).unwrap();
        }
    }
}

#[test]
fn readers_see_whole_states_while_another_process_rebuilds() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &numbered(0)).unwrap();
    let first = index.open().unwrap();
    let whole = snapshot(&first).unwrap();
    let mut child = rebuilding(scratch.path());
    let mut commits = std::collections::BTreeSet::new();
    // Enough reads to meet several rebuilds; a bound, so that a failure ends.
    for _ in 0..100_000 {
        if commits.len() > 8 {
            break;
        }
        let mut found = snapshot(&index.open().unwrap()).unwrap();
        commits.insert(found.build.commit.clone());
        found.build.commit = whole.build.commit.clone();
        assert_eq!(found, whole);
    }
    child.kill().unwrap();
    child.wait().unwrap();
    // The other process was at work, and the first reader still has what it opened.
    assert!(commits.len() > 8, "{commits:?}");
    assert_eq!(snapshot(&first).unwrap(), whole);
}

#[test]
fn a_rebuild_that_is_killed_leaves_an_index_and_no_lock() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &numbered(0)).unwrap();
    let whole = snapshot(&index.open().unwrap()).unwrap();
    for moment in 0..12 {
        let mut child = rebuilding(scratch.path());
        std::thread::sleep(Duration::from_millis(7 * moment));
        child.kill().unwrap();
        child.wait().unwrap();
        let mut found = snapshot(&index.open().unwrap()).unwrap();
        found.build.commit = whole.build.commit.clone();
        assert_eq!(found, whole);
        built(&index, &numbered(0)).unwrap();
    }
}

#[test]
fn only_one_rebuild_runs_at_a_time() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let types = ContentTypes::default();
    let running = index.rebuild(&types).unwrap();
    let other = SiteIndex::new(scratch.path().to_path_buf());
    assert_eq!(other.rebuild(&types).unwrap_err(), IndexError::InUse);
    drop(running);
    assert!(other.rebuild(&types).is_ok());
}
