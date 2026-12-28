//! The sitemap in an index of its own beside the content index: written while that is, with several processes,
//! and after damage (specs/039-live-content-updates research R6).

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use adapter_index::{SiteIndex, SiteSitemap};
use application::discovery::{Made, SitemapStore, SitemapWriting, Stored};
use application::index::{
    Among, ContentIndex, INDEX_SCHEMA_VERSION, IndexError, IndexRebuild, IndexStore, Search,
    snapshot,
};
use domain::configuration::{Fingerprint, TimeZoneName};
use domain::content::ContentKind;
use domain::discovery::{Section, SitemapFile};
use domain::search::Vocabulary;
use jiff::Timestamp;
use testkit::conformance::sitemap_store;
use testkit::content::{SAMPLE_ZONE, sample_custom_items, sample_indexed_items};

use testkit::random_searches::{language, terms, words};

use crate::files::{build, built};

/// The variable that makes [`the_other_writer`] write sitemaps into the index at its value.
const FOLDER: &str = "WHISPER_SITEMAP_FOLDER";

/// What the sitemap `number` was made from.
fn made(number: u32) -> Made {
    Made {
        key: Fingerprint::of(b"a site"),
        at: Timestamp::UNIX_EPOCH,
        until: None,
        entries: u64::from(number),
        without: Vec::new(),
    }
}

fn part(number: u32) -> SitemapFile {
    SitemapFile::Part {
        section: Section::Items(ContentKind::Post),
        number: NonZeroU32::new(number).unwrap_or(NonZeroU32::MIN),
    }
}

/// Writes the sitemap `number`, each of whose `files` files says so.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn write(store: &SiteSitemap, number: u32, files: u32) {
    let mut writing = store.write().unwrap();
    for file in 1..=files {
        let text = format!("{number} {}", "x".repeat(50_000));
        writing.put(&part(file), &text).unwrap();
    }
    writing.commit(&made(number)).unwrap();
}

/// The number of the sitemap whose files are all there in `store`.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
pub fn whole(store: &SiteSitemap, files: u32) -> Option<u64> {
    let made = store.made().unwrap()?;
    let number = |file| match store.file(&made.key, Timestamp::MAX, &part(file)).unwrap() {
        Stored::File(found) => {
            let text = store.text(&part(file), &found.tag).unwrap().unwrap();
            let text = std::io::read_to_string(text).unwrap();
            text.split(' ').next().unwrap().parse::<u64>().ok()
        }
        _ => None,
    };
    let numbers: Vec<_> = (1..=files).map(number).collect();
    assert!(numbers.iter().all(Option::is_some), "{numbers:?}");
    Some(made.entries)
}

/// The folder of the sitemap beside the index in `folder`.
fn own(folder: &Path) -> PathBuf {
    folder.join("sitemap")
}

fn indexed(folder: &Path) -> (SiteIndex, SiteSitemap) {
    let index = SiteIndex::new(folder.to_path_buf());
    let store = SiteSitemap::new(&index);
    (index, store)
}

#[test]
fn the_sitemap_beside_an_index_conforms() {
    let scratch = tempfile::tempdir().unwrap();
    let zone = TimeZoneName::parse(SAMPLE_ZONE).unwrap();
    let items = [sample_indexed_items(), sample_custom_items()].concat();
    let checked = sitemap_store::check(|| indexed(&scratch.path().join("one")), &items, &zone);
    assert_eq!(checked, Ok(()));
    // Beside the segments of a rebuild that was stopped before its merge.
    let each = NonZeroUsize::new(5).unwrap();
    let index = SiteIndex::in_segments(scratch.path().join("many"), each);
    let store = SiteSitemap::new(&index);
    assert_eq!(
        sitemap_store::check(|| (index, store), &items, &zone),
        Ok(())
    );
}

/// A search looks at the content only, too.
#[test]
fn a_sitemap_changes_no_search() {
    let scratch = tempfile::tempdir().unwrap();
    let (index, store) = indexed(scratch.path());
    let build = build(INDEX_SCHEMA_VERSION);
    let language = language();
    let (mut state, mut vocabulary) = (7, Vocabulary::new(language.as_ref()));
    let mut rebuild = index.rebuild(&build.types).unwrap();
    for item in sample_indexed_items() {
        let words = words(&mut state, &mut vocabulary);
        rebuild.put(&item, Some(&words)).unwrap();
    }
    rebuild.commit(&build).unwrap();
    let kinds: Vec<_> = build.types.kinds().collect();
    let found = || -> Vec<_> {
        let (index, mut state) = (index.open().unwrap(), 30);
        let search = |_| {
            let terms = terms(&mut state, language.as_ref());
            let search = Search {
                terms: &terms,
                kinds: &kinds,
                among: Among::All,
                by_date: false,
            };
            index.search(Timestamp::MAX, &search, 0, 10).unwrap()
        };
        (0..100).map(search).collect()
    };
    let before = found();
    assert!(before.iter().any(|matches| matches.total > 0));
    write(&store, 1, 3);
    // The scores are the same, too.
    assert_eq!(found(), before);
}

#[test]
fn an_open_file_says_which_it_is_and_how_much_is_left() {
    let folder = tempfile::tempdir().unwrap();
    let (index, store) = indexed(folder.path());
    let build = build(INDEX_SCHEMA_VERSION);
    index.rebuild(&build.types).unwrap().commit(&build).unwrap();
    write(&store, 1, 1);
    let found = store.file(&made(1).key, Timestamp::MAX, &part(1)).unwrap();
    let Stored::File(found) = found else {
        panic!("{found:?}");
    };
    let text = store.text(&part(1), &found.tag).unwrap().unwrap();
    let said = format!("{text:?}");
    assert!(said.contains("sitemap-items-posts-1.xml"), "{said}");
    assert!(said.contains("left: 50002"), "{said}");
}

#[test]
fn twenty_writings_leave_as_many_files_as_one() {
    let scratch = tempfile::tempdir().unwrap();
    let (index, store) = indexed(scratch.path());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let content = index.open().unwrap();
    let count = || fs::read_dir(own(scratch.path())).unwrap().count();
    let beside = files_in(scratch.path()).len();
    write(&store, 1, 3);
    assert_eq!(whole(&store, 3), Some(1));
    let after_one = count();
    for number in 2..=20 {
        write(&store, number, 3);
        assert_eq!(whole(&store, 3), Some(u64::from(number)));
    }
    // Windows keeps the files of the last one that was read.
    let kept = if cfg!(windows) { 12 } else { 0 };
    let after = count();
    assert!(after <= after_one + kept, "{after_one} files, then {after}");
    let segments = tantivy::Index::open_in_dir(own(scratch.path()))
        .unwrap()
        .searchable_segment_ids();
    assert_eq!(segments.unwrap().len(), 1);
    // Only the folder is new beside the content.
    assert_eq!(files_in(scratch.path()).len(), beside + 1);
    drop(content);
}

#[test]
fn two_servers_share_one_sitemap() {
    let scratch = tempfile::tempdir().unwrap();
    let (index, one) = indexed(scratch.path());
    let (_, other) = indexed(scratch.path());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert_eq!(other.made(), Ok(None));
    write(&one, 1, 2);
    assert_eq!((whole(&one, 2), whole(&other, 2)), (Some(1), Some(1)));
    write(&other, 2, 2);
    assert_eq!((whole(&one, 2), whole(&other, 2)), (Some(2), Some(2)));
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    assert_eq!((whole(&one, 2), whole(&other, 2)), (Some(2), Some(2)));
    // Windows removes no file that somebody has open.
    drop((one, other));
    fs::remove_dir_all(own(scratch.path())).unwrap();
    let (_, store) = indexed(scratch.path());
    assert_eq!(store.made(), Ok(None));
}

#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn files_in(folder: &Path) -> BTreeSet<PathBuf> {
    let files = fs::read_dir(folder).unwrap();
    files.map(|file| file.unwrap().path()).collect()
}

#[test]
fn a_damaged_file_is_an_error_and_the_next_sitemap_is_whole() {
    let scratch = tempfile::tempdir().unwrap();
    let (index, store) = indexed(scratch.path());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let content = snapshot(&index.open().unwrap()).unwrap();
    assert!(format!("{store:?} {:?}", store.write().unwrap()).contains("SiteSitemapWriting"));
    write(&store, 1, 2);
    let files = files_in(&own(scratch.path())).into_iter();
    let mut records = files.filter(|file| file.extension().is_some_and(|kind| kind == "store"));
    let (file, None) = (records.next().unwrap(), records.next()) else {
        panic!("more than one file has records");
    };
    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    *bytes.get_mut(middle).unwrap() ^= 1;
    fs::write(file, bytes).unwrap();
    assert!(matches!(store.made(), Err(IndexError::Damaged { .. })));
    // The content is not touched by it.
    assert_eq!(snapshot(&index.open().unwrap()).unwrap(), content);
    write(&store, 2, 2);
    assert_eq!(whole(&store, 2), Some(2));
    // Something else is where it says which state is committed.
    let committed = own(scratch.path()).join("meta.json");
    fs::remove_file(&committed).unwrap();
    fs::create_dir(&committed).unwrap();
    assert!(matches!(store.made(), Err(IndexError::Damaged { .. })));
}

#[test]
fn an_index_of_another_kind_is_replaced() {
    let scratch = tempfile::tempdir().unwrap();
    let (_, store) = indexed(scratch.path());
    let mut schema = tantivy::schema::Schema::builder();
    schema.add_u64_field("other", tantivy::schema::INDEXED);
    fs::create_dir(own(scratch.path())).unwrap();
    tantivy::Index::create_in_dir(own(scratch.path()), schema.build()).unwrap();
    write(&store, 1, 2);
    assert_eq!(whole(&store, 2), Some(1));
}

/// The child of the next test: run alone, it does nothing.
#[test]
fn the_other_writer() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        let (_, store) = indexed(Path::new(&folder));
        println!("began");
        for number in 2..=u32::MAX {
            write(&store, number, 3);
        }
    }
}

#[test]
fn a_writing_that_is_killed_leaves_a_whole_sitemap_and_no_lock() {
    let scratch = tempfile::tempdir().unwrap();
    let (index, store) = indexed(scratch.path());
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    let content = snapshot(&index.open().unwrap()).unwrap();
    write(&store, 1, 3);
    for moment in 0..12 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "sitemap::the_other_writer", "--nocapture"])
            .env(FOLDER, scratch.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        assert!(output.lines().any(|line| line.unwrap().contains("began")));
        std::thread::sleep(Duration::from_millis(9 * moment));
        // The last one is stopped after a commit of its own, however slow the machine is.
        // No text is read before that: another sitemap may come between finding a file and reading it.
        let entries = || store.made().unwrap().map(|made| made.entries);
        while moment == 11 && entries() == Some(1) {
            std::thread::sleep(Duration::from_millis(1));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(moment < 11 || whole(&store, 3) > Some(1));
        assert_eq!(snapshot(&index.open().unwrap()).unwrap(), content);
        write(&store, 1, 3);
        assert_eq!(whole(&store, 3), Some(1));
    }
}

#[test]
fn a_folder_that_cannot_be_made_or_locked_is_told() {
    let scratch = tempfile::tempdir().unwrap();
    let (_, store) = indexed(scratch.path());
    fs::write(own(scratch.path()), "a file").unwrap();
    let error = store.write().unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
    fs::remove_file(own(scratch.path())).unwrap();
    fs::create_dir_all(own(scratch.path()).join("rebuild.lock")).unwrap();
    let error = store.write().unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
}
