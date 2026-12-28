//! The folder of `SiteIndex`: where it is made, what replaces a damaged one, and what is left in it
//! (specs/030-site-search research R15).

use std::collections::BTreeSet;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

use adapter_index::SiteIndex;
use application::index::{
    ContentIndex, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexRebuild, IndexStore, snapshot,
};
use domain::configuration::TimeZoneName;
use domain::content::{ContentTypes, FieldName, FieldText, FieldValue};
use domain::repository::CommitId;
use testkit::content::{SAMPLE_ZONE, sample_indexed_items};

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn build(schema_version: u32) -> IndexBuild {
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
        html: domain::html::PermittedHtml::built_in().digest(),
        components: domain::component::Components::NONE.digest(),
        library: domain::media::Library::NONE.digest(),
        from_library: std::collections::BTreeMap::new(),
        not_shown: application::index::UsesNotShown::default(),
        language: None,
        former_page_bases: Vec::new(),
        line: 1,
        digest: domain::configuration::Fingerprint::of(b"index"),
    }
}

/// Builds `index` with the sample items as `build`.
pub fn built(index: &SiteIndex, build: &IndexBuild) -> Result<(), IndexError> {
    let mut rebuild = index.rebuild(&build.types)?;
    for item in sample_indexed_items() {
        rebuild.put(&item, None)?;
    }
    rebuild.commit(build)
}

/// The names of the files in `folder`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn names(folder: &Path) -> BTreeSet<String> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn a_missing_folder_is_made_by_the_first_rebuild() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("site").join("index");
    let index = SiteIndex::new(folder.clone());
    assert!(matches!(index.open(), Err(IndexError::Missing)));
    assert!(!folder.exists());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert_eq!(index.open().unwrap().build(), &build(INDEX_SCHEMA_VERSION));
}

/// The index holds hidden items too (R-38).
#[cfg(unix)]
#[test]
fn only_its_owner_can_open_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("index");
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    built(
        &SiteIndex::new(folder.clone()),
        &build(INDEX_SCHEMA_VERSION),
    )
    .unwrap();
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_folder_never_built_holds_no_index() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    drop(index.rebuild(&ContentTypes::default()).unwrap());
    assert!(matches!(index.open(), Err(IndexError::Missing)));
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(index.open().is_ok());
}

#[test]
fn a_folder_that_cannot_be_made_is_unwritable() {
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("file");
    fs::write(&file, b"not a folder").unwrap();
    let index = SiteIndex::new(file.join("index"));
    assert!(matches!(
        index.rebuild(&ContentTypes::default()),
        Err(IndexError::Unwritable { path, .. }) if path == file.join("index")
    ));
}

/// The parts of the index that a folder is in the way of: the lock of a rebuild, and the file that
/// names what is committed, which is also not readable then.
#[test]
fn a_folder_in_the_place_of_a_file_is_reported() {
    let types = ContentTypes::default();
    for name in ["rebuild.lock", "meta.json"] {
        let scratch = tempfile::tempdir().unwrap();
        fs::create_dir(scratch.path().join(name)).unwrap();
        let index = SiteIndex::new(scratch.path().to_path_buf());
        assert!(
            matches!(index.rebuild(&types), Err(IndexError::Unwritable { .. })),
            "{name}"
        );
        let opened = index.open().unwrap_err();
        assert_eq!(
            matches!(opened, IndexError::Damaged { .. }),
            name == "meta.json",
            "{opened:?}"
        );
    }
}

#[test]
fn damage_to_any_file_is_reported_and_replaced() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let whole = snapshot(&index.open().unwrap()).unwrap();
    // These are locks, and hold nothing.
    let unread = [".tantivy-meta.lock", ".tantivy-writer.lock", "rebuild.lock"];
    let files: Vec<String> = names(scratch.path())
        .into_iter()
        .filter(|name| !unread.contains(&name.as_str()))
        .collect();
    assert!(files.len() > 4, "{files:?}");
    for name in files {
        let file = scratch.path().join(&name);
        let bytes = fs::read(&file).unwrap();
        let mut flipped = bytes.clone();
        flipped[bytes.len() / 2] ^= 0xFF;
        let half = bytes[..bytes.len() / 2].to_vec();
        for wrong in [Vec::new(), b"not an index at all".to_vec(), flipped, half] {
            fs::write(&file, &wrong).unwrap();
            let opened = index.open();
            assert!(
                matches!(opened, Err(IndexError::Damaged { .. })),
                "{name} with {} bytes: {opened:?}",
                wrong.len()
            );
        }
        fs::remove_file(&file).unwrap();
        let expected = index.open().unwrap_err();
        if name == "meta.json" {
            assert_eq!(expected, IndexError::Missing);
        } else {
            assert!(matches!(expected, IndexError::Damaged { .. }), "{name}");
        }
        fs::write(&file, &bytes).unwrap();
        assert_eq!(snapshot(&index.open().unwrap()).unwrap(), whole);
    }
}

#[test]
fn an_index_that_cannot_be_opened_is_replaced() {
    for (name, bytes) in [
        ("meta.json", &b""[..]),
        ("meta.json", b"not an index at all"),
        // One of the present engine with other fields, as an extension of it could leave.
        (
            "meta.json",
            br#"{"index_settings":{"docstore_compression":"lz4","docstore_blocksize":16384},"segments":[],"schema":[],"opstamp":0}"#,
        ),
    ] {
        let scratch = tempfile::tempdir().unwrap();
        let index = SiteIndex::new(scratch.path().to_path_buf());
        built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
        fs::write(scratch.path().join(name), bytes).unwrap();
        fs::write(scratch.path().join("content.old"), b"of an earlier version").unwrap();
        built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
        let reader = index.open().unwrap();
        assert_eq!(reader.build(), &build(INDEX_SCHEMA_VERSION));
        let first = sample_indexed_items().into_iter().next().unwrap();
        assert_eq!(reader.get(&first.item.id()), Ok(Some(first)));
        assert!(!scratch.path().join("content.old").exists(), "{name}");
    }
}

#[test]
fn an_index_of_another_schema_is_stale_until_rebuilt() {
    for other in [1, 9, INDEX_SCHEMA_VERSION + 1] {
        let scratch = tempfile::tempdir().unwrap();
        let index = SiteIndex::new(scratch.path().to_path_buf());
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
fn rebuilds_leave_no_old_files() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let after_one = names(scratch.path()).len();
    // One that leaves several segments, and one that is dropped.
    let each = NonZeroUsize::new(5).unwrap();
    let several = SiteIndex::in_segments(scratch.path().to_path_buf(), each);
    built(&several, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(names(scratch.path()).len() > after_one);
    let mut dropped = several.rebuild(&ContentTypes::default()).unwrap();
    for item in sample_indexed_items() {
        dropped.put(&item, None).unwrap();
    }
    drop(dropped);
    // Under readers, which on Windows keep the files they opened, and then without one.
    for _ in 0..20 {
        let reader = index.open().unwrap();
        built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
        assert!(snapshot(&reader).is_ok());
    }
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert_eq!(names(scratch.path()).len(), after_one);
}

/// The content of a former commit is there only while it is compared (specs/039-live-content-updates research R14).
#[test]
fn an_index_is_removed_with_its_folder() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("told");
    let index = SiteIndex::new(folder.clone());
    assert_eq!(index.remove(), Ok(()));
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(index.open().is_ok());
    assert_eq!(index.remove(), Ok(()));
    assert!(!folder.exists());
    assert_eq!(index.remove(), Ok(()));
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(index.open().is_ok());
    // Something else is in its place.
    fs::write(scratch.path().join("file"), "").unwrap();
    let index = SiteIndex::new(scratch.path().join("file"));
    let error = index.remove().unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
}

/// `tantivy` would keep a list of its files. Which there are is read from the folder instead.
#[test]
fn only_files_of_segments_that_nothing_uses_are_removed() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(!scratch.path().join(".managed.json").exists());
    let segment = "0123456789abcdef0123456789abcdef";
    // As a rebuild leaves it that a power failure ends, and a list that nothing reads.
    let unused = format!("{segment}.store");
    let others = [
        ".managed.json".to_owned(),
        "notes.txt".to_owned(),
        segment.to_owned(),
        format!("{segment}.a file"),
        format!("{}.store", segment.replace('0', "x")),
    ];
    for name in others.iter().chain([&unused]) {
        fs::write(scratch.path().join(name), b"not a list").unwrap();
    }
    assert!(index.open().is_ok());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert!(index.open().is_ok());
    assert!(!scratch.path().join(unused).exists());
    for name in others {
        assert!(scratch.path().join(&name).exists(), "{name}");
    }
}

#[test]
fn a_key_that_the_engine_would_drop_is_an_error() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let types = testkit::content::sample_field_types();
    let mut rebuild = index.rebuild(&types).unwrap();
    // No single value is that long, but a list has no limit, and a value of a list that itself is
    // a list can only be made by hand.
    let text = FieldText::new("\u{10348}".repeat(FieldText::MAX)).unwrap();
    let long = FieldValue::List(vec![FieldValue::Text(text); 2]);
    let name = FieldName::new("ingredients").unwrap();
    let mut item = testkit::content::sample_custom_items()
        .into_iter()
        .find(|item| item.item.kind().folder() == "recipes")
        .unwrap();
    item.item = item
        .item
        .with_fields([(name, FieldValue::List(vec![long]))].into_iter().collect());
    let refused = rebuild.put(&item, None).unwrap_err();
    assert!(refused.to_string().contains("65530"), "{refused}");
}

#[test]
fn a_reader_outlives_its_index_handle() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let reader = index.open().unwrap();
    drop(index);
    let first = sample_indexed_items().into_iter().next().unwrap();
    assert_eq!(reader.get(&first.item.id()), Ok(Some(first)));
}

#[test]
fn a_reader_and_a_rebuild_describe_themselves_without_their_items() {
    let scratch = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(scratch.path().to_path_buf());
    let rebuild = index.rebuild(&ContentTypes::default()).unwrap();
    assert!(format!("{rebuild:?}").starts_with("SiteRebuild"));
    drop(rebuild);
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let reader = index.open().unwrap();
    let described = format!("{reader:?}");
    assert!(described.starts_with("SiteReader"), "{described}");
    assert!(described.contains("schema_version"), "{described}");
}

/// specs/038-sitemaps-discovery research R4: a filter reads every item apart from the visitors.
#[test]
fn a_reader_apart_has_the_same_and_stays_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    let index = SiteIndex::new(folder.path().join("index"));
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let reader = index.open().unwrap();
    let all = snapshot(&reader).unwrap();
    let apart = reader.apart().unwrap();
    drop(reader);
    assert_eq!(snapshot(&apart).unwrap(), all);
}
