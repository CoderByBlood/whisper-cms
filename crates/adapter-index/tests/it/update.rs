//! Updates of single records on the disk: a process that ends in the middle of one, many of them with tidying,
//! and an index that cannot be updated (specs/039-live-content-updates research R1, R5).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use adapter_index::SiteIndex;
use application::index::{
    Asked, ContentIndex as _, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild as _,
    IndexStore, IndexUpdate as _, IndexedItem, ItemState, RecordName, RecordState, Used, snapshot,
};
use domain::address::Address;
use domain::configuration::Fingerprint;
use domain::content::{ContentId, ContentTypes};
use domain::repository::{CommitId, RepositoryPath};
use testkit::content::{sample_custom_items, sample_indexed_items, sample_types};

use crate::files::{build, built};

/// The variable that makes [`the_other_process`] update the index at its value.
const FOLDER: &str = "WHISPER_UPDATED_FOLDER";

/// The build record of the update `number`.
fn numbered(number: u8) -> IndexBuild {
    IndexBuild {
        commit: CommitId::from_bytes([number; 20]),
        ..build(INDEX_SCHEMA_VERSION)
    }
}

/// The item that every update changes, as the update `number` leaves it.
fn changed(number: u8) -> IndexedItem {
    IndexedItem {
        body: format!("update {number}"),
        ..sample_indexed_items().swap_remove(0)
    }
}

/// Writes what the update `number` changes into `index`.
fn update(index: &SiteIndex, number: u8) -> Result<(), IndexError> {
    let build = numbered(number);
    let mut update = index.update(&build.types)?;
    update.put(&changed(number), None)?;
    update.commit(&build)
}

/// The number of segments of the index in `folder`.
fn segments(folder: &Path) -> usize {
    let index = tantivy::Index::open_in_dir(folder).unwrap();
    index.searchable_segment_ids().unwrap().len()
}

/// The child of the next test: run alone, it does nothing.
#[test]
fn the_other_process() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        let index = SiteIndex::new(Path::new(&folder).to_path_buf());
        println!("began");
        for number in (1..=u8::MAX).cycle() {
            update(&index, number).unwrap();
            if number.is_multiple_of(5) {
                index.tidy().unwrap();
            }
        }
    }
}

#[test]
fn an_update_that_is_killed_is_whole_or_not_there() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &numbered(0)).unwrap();
    update(&index, 0).unwrap();
    let id = changed(0).item.id();
    for moment in 0..24 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "update::the_other_process", "--nocapture"])
            .env(FOLDER, scratch.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        assert!(output.lines().any(|line| line.unwrap().contains("began")));
        std::thread::sleep(Duration::from_millis(5 * moment));
        child.kill().unwrap();
        child.wait().unwrap();
        // The record is the one of the commit that the index names, and nothing is locked.
        let found = index.open().unwrap();
        let of = |number| numbered(number).commit == found.build().commit;
        let number = (0..=u8::MAX).find(|number| of(*number)).unwrap();
        assert_eq!(found.get(&id), Ok(Some(changed(number))));
        update(&index, 0).unwrap();
    }
}

#[test]
fn a_hundred_updates_with_tidying_leave_what_a_rebuild_does() {
    let scratch = tempfile::tempdir().unwrap();
    let (updated, rebuilt) = (
        scratch.path().join("updated"),
        scratch.path().join("rebuilt"),
    );
    let index = SiteIndex::new(updated.clone());
    built(&index, &numbered(0)).unwrap();
    let files = |folder: &Path| fs::read_dir(folder).unwrap().count();
    let first = files(&updated);
    let mut most = 0;
    for number in 1..=100 {
        update(&index, number).unwrap();
        most = segments(&updated).max(most);
        if number.is_multiple_of(20) {
            let before = snapshot(&index.open().unwrap()).unwrap();
            index.tidy().unwrap();
            assert_eq!(snapshot(&index.open().unwrap()).unwrap(), before);
            assert_eq!(
                (segments(&updated), files(&updated)),
                (1, first),
                "{number}"
            );
        }
    }
    assert!((2..=21).contains(&most), "{most}");
    let other = SiteIndex::new(rebuilt);
    built(&other, &numbered(100)).unwrap();
    update(&other, 100).unwrap();
    let [updated, rebuilt] = [&index, &other].map(|index| snapshot(&index.open().unwrap()));
    assert_eq!(updated, rebuilt);
}

#[test]
fn an_index_that_cannot_be_read_is_not_updated_and_stays() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let types = ContentTypes::default();
    assert_eq!(index.update(&types).unwrap_err(), IndexError::Missing);
    assert_eq!(fs::read_dir(scratch.path()).unwrap().count(), 0);
    built(&index, &build(INDEX_SCHEMA_VERSION - 1)).unwrap();
    let stale = IndexError::Stale {
        found: INDEX_SCHEMA_VERSION - 1,
    };
    assert_eq!(index.update(&types).unwrap_err(), stale);
    // Neither holds the lock afterwards.
    built(&index, &numbered(0)).unwrap();
    fs::write(scratch.path().join("meta.json"), "{}").unwrap();
    let damaged = index.update(&types).unwrap_err();
    assert!(matches!(damaged, IndexError::Damaged { .. }), "{damaged}");
    let unwritable = index.tidy().unwrap_err();
    assert!(
        matches!(unwritable, IndexError::Unwritable { .. }),
        "{unwritable}"
    );
    built(&index, &numbered(0)).unwrap();
    assert!(index.open().is_ok());
}

/// The state of an item.
fn state() -> RecordState {
    let digest = Fingerprint::of(b"state");
    RecordState {
        stored: digest,
        item: Some(ItemState {
            facts: digest,
            shown: digest,
            mistakes: 0,
            used: Used::default(),
        }),
    }
}

#[test]
fn a_medium_with_the_longest_path_is_found_by_who_asked_for_it() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let build = numbered(0);
    let long = format!("media/{}tea.png", "a/".repeat(2_041))
        .chars()
        .take(4_096)
        .collect::<String>();
    let asked = Asked::Medium(RepositoryPath::new(&long).unwrap());
    assert!(long.len() > 4_090);
    let other = RepositoryPath::new(long.replace("tea", "cup")).unwrap();
    let id = changed(0).item.id();
    let mut rebuild = index.rebuild(&build.types).unwrap();
    let all = BTreeSet::from([asked.clone()]);
    rebuild.put_asked(&id, &all).unwrap();
    rebuild.commit(&build).unwrap();
    let found = index.open().unwrap();
    assert_eq!(found.asked_for(&asked), Ok(BTreeSet::from([id])));
    assert_eq!(found.asked_for(&Asked::Medium(other)), Ok(BTreeSet::new()));
}

/// No update writes such an index: its build record does not have the kind of an item.
#[test]
fn the_state_of_an_item_of_an_unknown_kind_is_damage() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let id: ContentId = sample_custom_items().first().unwrap().item.id();
    let mut build = numbered(0);
    build.types = sample_types();
    let asked = Asked::Item(id.clone());
    let mut rebuild = index.rebuild(&build.types).unwrap();
    let all = BTreeSet::from([asked.clone()]);
    rebuild.put_asked(&id, &all).unwrap();
    rebuild.put_state(&RecordName::Item(id), &state()).unwrap();
    build.types = ContentTypes::default();
    rebuild.commit(&build).unwrap();
    let found = index.open().unwrap();
    assert!(matches!(found.states(), Err(IndexError::Damaged { .. })));
    let asking = found.asked_for(&asked);
    assert!(
        matches!(asking, Err(IndexError::Damaged { .. })),
        "{asking:?}"
    );
}

/// Small records are written many at a time: the last one of an item is there, and none of an item that was removed
/// while its record waited.
#[test]
fn records_that_wait_are_written_in_their_order() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let build = numbered(0);
    let at = |number: u32| {
        let address = Address::new([format!("{}{number}", "a".repeat(200))]).unwrap();
        changed(0).with_address(Some(address))
    };
    // More than two times what waits at most.
    let last = 8_000;
    let mut rebuild = index.rebuild(&build.types).unwrap();
    for number in 0..=last {
        rebuild.put(&at(number), None).unwrap();
    }
    rebuild.commit(&build).unwrap();
    let id = changed(0).item.id();
    let described = |item: IndexedItem| IndexedItem {
        body: String::new(),
        ..item
    };
    let found = index.open().unwrap();
    assert_eq!(found.get(&id), Ok(Some(at(last))));
    assert_eq!(found.described(&id), Ok(Some(described(at(last)))));

    let mut update = index.update(&build.types).unwrap();
    update.put(&at(1), None).unwrap();
    update.remove(&RecordName::Item(id.clone())).unwrap();
    update.commit(&build).unwrap();
    let found = index.open().unwrap();
    assert_eq!((found.get(&id), found.described(&id)), (Ok(None), Ok(None)));
}
