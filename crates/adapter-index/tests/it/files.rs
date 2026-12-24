//! The index file of `RedbIndex`: where it is made, what replaces a damaged one, and who may
//! open it (research R2, R3).

use std::fs;
use std::path::Path;
use std::process::Command;

use adapter_index::{INDEX_FILE, RedbIndex};
use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore,
};
use domain::configuration::TimeZoneName;
use domain::repository::CommitId;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};

/// The variable that makes [`a_second_process_finds_the_index_in_use`]'s child probe the index
/// at its value.
const PROBE: &str = "WHISPER_INDEX_PROBE";

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn build(schema_version: u32) -> IndexBuild {
    IndexBuild {
        schema_version,
        commit: CommitId::from_bytes([3; 20]),
        zone: TimeZoneName::parse(SAMPLE_ZONE).unwrap(),
        posts: 0,
        pages: 0,
        taxonomies: domain::content::Taxonomies::default(),
        types: domain::content::ContentTypes::default(),
        custom: std::collections::BTreeMap::new(),
        permalinks: domain::address::Permalinks::default(),
        redirects: testkit::content::default_redirects().digest(testkit::content::sample_base()),
        former_page_bases: Vec::new(),
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

/// Builds `index` with the sample items as `build`.
fn built(index: &RedbIndex, build: &IndexBuild) -> Result<(), IndexError> {
    let mut rebuild = index.rebuild()?;
    for item in sample_indexed_items() {
        rebuild.put(&item)?;
    }
    rebuild.commit(build)
}

#[test]
fn a_missing_folder_is_made_by_the_first_rebuild() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("site").join("index");
    let index = RedbIndex::new(folder.clone());
    assert!(matches!(index.open(), Err(IndexError::Missing)));
    assert!(!folder.exists());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(folder.join(INDEX_FILE).is_file());
    assert_eq!(index.file(), folder.join(INDEX_FILE));
    assert_eq!(index.open().unwrap().build(), &build(INDEX_SCHEMA_VERSION));
}

#[test]
fn a_file_never_built_holds_no_index() {
    let scratch = tempfile::tempdir().unwrap();
    let index = RedbIndex::new(scratch.path().to_path_buf());
    drop(index.rebuild().unwrap());
    assert!(index.file().is_file());
    assert!(matches!(index.open(), Err(IndexError::Missing)));
    // A new handle, which opens the file itself, finds the same.
    drop(index);
    let index = RedbIndex::new(scratch.path().to_path_buf());
    assert!(matches!(index.open(), Err(IndexError::Missing)));
}

#[test]
fn a_folder_that_cannot_be_made_is_unwritable() {
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("file");
    fs::write(&file, b"not a folder").unwrap();
    let folder = file.join("index");
    let index = RedbIndex::new(folder);
    assert!(matches!(
        index.rebuild(),
        Err(IndexError::Unwritable { path, .. }) if path == file.join("index")
    ));
}

#[test]
fn a_damaged_file_or_one_of_another_format_is_reported_and_replaced() {
    for bytes in [&b""[..], b"not an index at all", &[0xff; 4096][..]] {
        let scratch = tempfile::tempdir().unwrap();
        fs::write(scratch.path().join(INDEX_FILE), bytes).unwrap();
        let index = RedbIndex::new(scratch.path().to_path_buf());
        assert!(
            matches!(index.open(), Err(IndexError::Damaged { .. })),
            "{bytes:?}"
        );
        built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
        let reader = index.open().unwrap();
        assert_eq!(reader.build(), &build(INDEX_SCHEMA_VERSION));
        let first = sample_indexed_items().into_iter().next().unwrap();
        assert_eq!(reader.get(&first.item.id()), Ok(Some(first)));
    }
}

#[test]
fn an_index_of_another_schema_is_stale_until_rebuilt() {
    // Version 1, without visibility (feature 10); version 3, without custom kinds (feature 12);
    // version 4, without addresses (feature 13); version 5, with an archive row for each item of
    // a term; version 6, without redirects (feature 14); and a later one.
    for other in [1, 3, 4, 5, 6, 7, 8, INDEX_SCHEMA_VERSION + 1] {
        let scratch = tempfile::tempdir().unwrap();
        let index = RedbIndex::new(scratch.path().to_path_buf());
        built(&index, &build(other)).unwrap();
        assert!(matches!(
            index.open(),
            Err(IndexError::Stale { found }) if found == other
        ));
        built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
        assert!(index.open().is_ok());
    }
}

#[test]
fn a_second_handle_on_an_open_index_finds_it_in_use() {
    let scratch = tempfile::tempdir().unwrap();
    let index = RedbIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let other = RedbIndex::new(scratch.path().to_path_buf());
    assert!(matches!(other.open(), Err(IndexError::InUse)));
    assert!(matches!(other.rebuild(), Err(IndexError::InUse)));
    drop(index);
    assert!(other.open().is_ok());
}

#[test]
fn a_second_process_finds_the_index_in_use() {
    let scratch = tempfile::tempdir().unwrap();
    let index = RedbIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "files::probe_the_index",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PROBE, scratch.path())
        .status()
        .unwrap();
    assert!(status.success());
}

/// The child of [`a_second_process_finds_the_index_in_use`]: run alone, it does nothing.
#[test]
fn probe_the_index() {
    if let Some(folder) = std::env::var_os(PROBE) {
        let index = RedbIndex::new(Path::new(&folder).to_path_buf());
        assert!(matches!(index.open(), Err(IndexError::InUse)));
        assert!(matches!(index.rebuild(), Err(IndexError::InUse)));
    }
}

#[test]
fn a_reader_outlives_its_index_handle() {
    let scratch = tempfile::tempdir().unwrap();
    let index = RedbIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let reader = index.open().unwrap();
    drop(index);
    let first = sample_indexed_items().into_iter().next().unwrap();
    assert_eq!(reader.get(&first.item.id()), Ok(Some(first)));
    // While the reader lives, the file stays open, and a new handle finds it in use.
    let other = RedbIndex::new(scratch.path().to_path_buf());
    assert!(matches!(other.open(), Err(IndexError::InUse)));
    drop(reader);
    assert!(other.open().is_ok());
}

#[test]
fn a_reader_and_a_rebuild_describe_themselves_without_their_items() {
    let scratch = tempfile::tempdir().unwrap();
    let index = RedbIndex::new(scratch.path().to_path_buf());
    let rebuild = index.rebuild().unwrap();
    assert!(format!("{rebuild:?}").starts_with("RedbRebuild"));
    drop(rebuild);
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let reader = index.open().unwrap();
    let described = format!("{reader:?}");
    assert!(described.starts_with("RedbReader"), "{described}");
    assert!(described.contains("schema_version"), "{described}");
}
