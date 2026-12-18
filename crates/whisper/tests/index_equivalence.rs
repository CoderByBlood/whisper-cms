//! The merge gate of the content index (research R10; FR-009, FR-010, SC-003; acceptance
//! scenarios of US3): from one commit, whatever the index held before and in whatever order its
//! items are written, a rebuild gives the same answers to every query.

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

use adapter_index::{INDEX_FILE, RedbIndex};
use application::index::{
    ContentIndex, IndexBuild, IndexError, IndexRebuild, IndexSnapshot, IndexStore, IndexedItem,
    snapshot,
};
use site_repository::{ONE, Site, assert_status};

/// A post of `index`: published with a date for most, a draft without one for every third.
fn post(index: usize) -> Vec<u8> {
    let status = if index.is_multiple_of(3) {
        "status = \"draft\"\n".to_owned()
    } else {
        format!(
            "status = \"published\"\ndate = 2026-{:02}-{:02}\n",
            1 + index % 12,
            1 + index % 28
        )
    };
    format!("+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\n{status}+++\nBody {index}\n")
        .into_bytes()
}

/// A page of a three-level tree.
fn page(title: &str, parent: Option<&str>) -> Vec<u8> {
    let parent = parent.map_or_else(String::new, |parent| format!("parent: {parent}\n"));
    format!("---\ntitle: {title}\nauthor: ana\n{parent}---\n{title} body\n").into_bytes()
}

/// The content of a site: posts in two folders, and pages under one another.
fn content(posts: usize) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = (0..posts)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 2),
                post(index),
            )
        })
        .collect();
    files.push(("content/pages/docs.md".to_owned(), page("Docs", None)));
    files.push((
        "content/pages/docs/guide.md".to_owned(),
        page("Guide", Some("docs")),
    ));
    files.push((
        "content/pages/docs/guide/start.md".to_owned(),
        page("Start", Some("docs/guide")),
    ));
    files.push(("content/pages/about.md".to_owned(), page("About", None)));
    files
}

fn commit(site: &Site, files: &[(String, Vec<u8>)]) {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
}

fn folder(site: &Site) -> PathBuf {
    site.work.join("site").join("index")
}

fn rebuild(site: &Site) {
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
}

/// The snapshot of the site's index, with the file closed again afterwards.
fn snapshot_of(site: &Site) -> IndexSnapshot {
    let index = RedbIndex::new(folder(site)).open().unwrap();
    snapshot(&index).unwrap()
}

/// The index's items, in identity order.
fn items(site: &Site) -> (IndexBuild, Vec<IndexedItem>) {
    let index = RedbIndex::new(folder(site)).open().unwrap();
    let taken = snapshot(&index).unwrap();
    let items = taken
        .items
        .into_iter()
        .filter_map(|(_, item)| item)
        .collect();
    (index.build().clone(), items)
}

/// Writes `items` as `build` into a new index at `folder`, in the order given.
fn written(folder: PathBuf, build: &IndexBuild, items: &[IndexedItem]) -> IndexSnapshot {
    let index = RedbIndex::new(folder);
    let mut rebuild = index.rebuild().unwrap();
    for item in items {
        rebuild.put(item).unwrap();
    }
    rebuild.commit(build).unwrap();
    snapshot(&index.open().unwrap()).unwrap()
}

#[test]
fn every_starting_state_rebuilds_to_the_same_index() {
    let site = Site::new(ONE);
    commit(&site, &content(20));
    rebuild(&site);
    let older = snapshot_of(&site);
    commit(&site, &content(40));
    // Over the index of an older commit.
    rebuild(&site);
    let expected = snapshot_of(&site);
    assert_ne!(expected, older);
    assert_eq!(expected.posts.len(), 40);
    // From nothing: the folder deleted.
    fs::remove_dir_all(folder(&site)).unwrap();
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // Over a damaged file.
    fs::write(folder(&site).join(INDEX_FILE), b"damaged beyond repair").unwrap();
    assert!(matches!(
        RedbIndex::new(folder(&site)).open(),
        Err(IndexError::Damaged { .. })
    ));
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // Over an index of another schema version, which must be rebuilt before it is read.
    let (build, items) = items(&site);
    let other = IndexBuild {
        schema_version: build.schema_version + 1,
        ..build.clone()
    };
    {
        let index = RedbIndex::new(folder(&site));
        let mut rebuild = index.rebuild().unwrap();
        for item in &items {
            rebuild.put(item).unwrap();
        }
        rebuild.commit(&other).unwrap();
        let stale = index.open().unwrap_err();
        assert!(matches!(stale, IndexError::Stale { .. }));
        assert!(stale.to_string().contains("whisper rebuild-index"));
    }
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // With the items written in reverse and in a shuffled order.
    let mut reversed = items.clone();
    reversed.reverse();
    assert_eq!(
        written(site.work.join("reversed"), &build, &reversed),
        expected
    );
    let mut shuffled = items;
    let count = shuffled.len();
    for at in 0..count {
        shuffled.swap(at, (at * 7 + 3) % count);
    }
    assert_eq!(
        written(site.work.join("shuffled"), &build, &shuffled),
        expected
    );
}
