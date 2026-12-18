//! The merge gate of the content index (research R10; FR-009, FR-010, SC-003; acceptance
//! scenarios of US3): from one commit, whatever the index held before and in whatever order its
//! items are written, a rebuild gives the same answers to every query.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::site_repository;

use std::fs;
use std::path::PathBuf;

use adapter_index::{INDEX_FILE, RedbIndex};
use application::index::{
    ContentIndex, IndexBuild, IndexError, IndexRebuild, IndexSnapshot, IndexStore, IndexedItem,
    IndexedTerm, snapshot,
};
use site_repository::{ONE, Site, assert_status};

/// A post of `index`, of every status in turn: a draft without a date, published, published and
/// sticky, scheduled, private, and scheduled and sticky, each dated but the draft. Each but every
/// fifth has categories (`rust` naming `guides/rust` by its slug) and tags.
fn post(index: usize) -> Vec<u8> {
    let date = format!("date = 2026-{:02}-{:02}\n", 1 + index % 12, 1 + index % 28);
    let status = match index % 6 {
        0 => "status = \"draft\"\n".to_owned(),
        1 => format!("status = \"published\"\n{date}"),
        2 => format!("status = \"published\"\nsticky = true\n{date}"),
        3 => format!("status = \"scheduled\"\n{date}"),
        4 => format!("status = \"private\"\n{date}"),
        _ => format!("status = \"scheduled\"\nsticky = true\n{date}"),
    };
    let categories = match index % 3 {
        0 => "[\"rust\"]",
        1 => "[\"guides\", \"news\"]",
        _ => "[\"news\"]",
    };
    let terms = if index.is_multiple_of(5) {
        String::new()
    } else {
        format!(
            "categories = {categories}\ntags = [\"t{}\", \"all\"]\n",
            index % 4
        )
    };
    format!("+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\n{status}{terms}+++\nBody {index}\n")
        .into_bytes()
}

/// A page of a three-level tree, with `status` (such as `status: published`).
fn page(title: &str, parent: Option<&str>, status: &str) -> Vec<u8> {
    let parent = parent.map_or_else(String::new, |parent| format!("parent: {parent}\n"));
    format!("---\ntitle: {title}\nauthor: ana\n{parent}{status}\n---\n{title} body\n").into_bytes()
}

/// The categories of the site.
const CATEGORIES: &str = "[[terms]]\npath = \"guides\"\nname = \"Guides\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n\n[[terms]]\npath = \"news\"\nname = \"News\"\ndescription = \"What is new.\"\n";

/// The content of a site: posts in two folders, pages under one another, and the categories.
fn content(posts: usize) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = (0..posts)
        .map(|index| {
            (
                format!("content/posts/{}/p{index}.md", index % 2),
                post(index),
            )
        })
        .collect();
    files.push((
        "content/pages/docs.md".to_owned(),
        page("Docs", None, "status: published\ndate: 2026-02-01"),
    ));
    files.push((
        "content/pages/docs/guide.md".to_owned(),
        page("Guide", Some("docs"), "status: scheduled\ndate: 2027-01-01"),
    ));
    files.push((
        "content/pages/docs/guide/start.md".to_owned(),
        page("Start", Some("docs/guide"), "status: published"),
    ));
    files.push((
        "content/pages/about.md".to_owned(),
        page("About", None, "status: private"),
    ));
    files.push((
        "content/taxonomies/categories.toml".to_owned(),
        CATEGORIES.as_bytes().to_vec(),
    ));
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

/// The index's items, in identity order, and its terms, in order.
fn items(site: &Site) -> (IndexBuild, Vec<IndexedItem>, Vec<IndexedTerm>) {
    let index = RedbIndex::new(folder(site)).open().unwrap();
    let taken = snapshot(&index).unwrap();
    let items = taken
        .items
        .into_iter()
        .filter_map(|(_, item)| item)
        .collect();
    let terms = taken.terms.into_iter().map(|(term, _)| term).collect();
    (index.build().clone(), items, terms)
}

/// Writes `items` and `terms` as `build` into a new index at `folder`, in the order given.
fn written(
    folder: PathBuf,
    build: &IndexBuild,
    items: &[IndexedItem],
    terms: &[IndexedTerm],
) -> IndexSnapshot {
    let index = RedbIndex::new(folder);
    let mut rebuild = index.rebuild().unwrap();
    for item in items {
        rebuild.put(item).unwrap();
    }
    for term in terms {
        rebuild.put_term(term).unwrap();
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
    // `guides`, `guides/rust`, and `news`, then `all` and `t0` to `t3`; and archives and filters
    // that hold visible posts.
    assert_eq!(expected.terms.len(), 8);
    assert!(expected.archives.iter().any(|(_, archives, filters)| {
        archives.iter().any(|(_, [posts, _])| !posts.is_empty())
            && filters.iter().any(|(_, posts)| !posts.is_empty())
    }));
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
    let (build, items, terms) = items(&site);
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
    // With the items and terms written in reverse and in a shuffled order.
    let mut reversed = items.clone();
    reversed.reverse();
    let mut backwards = terms.clone();
    backwards.reverse();
    assert_eq!(
        written(site.work.join("reversed"), &build, &reversed, &backwards),
        expected
    );
    let mut shuffled = items;
    let count = shuffled.len();
    for at in 0..count {
        shuffled.swap(at, (at * 7 + 3) % count);
    }
    assert_eq!(
        written(site.work.join("shuffled"), &build, &shuffled, &terms),
        expected
    );
}
