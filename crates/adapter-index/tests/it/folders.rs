//! Several indexes of one site beside each other, of which one is present (specs/040-blue-green-swaps research R3).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::Path;

use adapter_index::{SiteIndex, SiteIndexes, SiteSitemap};
use application::discovery::SitemapStore as _;
use application::index::{INDEX_SCHEMA_VERSION, IndexError, IndexStore, snapshot};
use domain::content::ContentTypes;

use crate::files::{build, built};
use crate::sitemap::{whole, write};

/// The names of what is in `folder`.
fn names(folder: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    { entries.map(|entry| entry.file_name()) }
        .filter_map(|name| name.into_string().ok())
        .collect()
}

/// The numbered folders in `folder`.
fn numbers(folder: &Path) -> Vec<u64> {
    { names(folder).into_iter() }
        .filter_map(|name| name.parse().ok())
        .collect()
}

/// A new index in `indexes`, with content.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn filled(indexes: &SiteIndexes) -> SiteIndex {
    let index = indexes.beside(None).unwrap();
    built(&index, &build(INDEX_SCHEMA_VERSION)).unwrap();
    index
}

#[test]
fn there_is_none_before_one_is_taken_and_asking_writes_nothing() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("index");
    let indexes = SiteIndexes::new(folder.clone());
    assert!(indexes.present().unwrap().is_none());
    assert!(!folder.exists());
    let index = filled(&indexes);
    assert!(indexes.present().unwrap().is_none());
    indexes.take(&index).unwrap();
    let present = indexes.present().unwrap().unwrap();
    assert_eq!(
        snapshot(&present.open().unwrap()),
        snapshot(&index.open().unwrap())
    );
}

#[test]
fn a_copy_has_the_content_and_goes_its_own_way() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    let first = filled(&indexes);
    let before = snapshot(&first.open().unwrap()).unwrap();
    let copy = indexes.beside(Some(&first)).unwrap();
    assert_eq!(snapshot(&copy.open().unwrap()).unwrap(), before);
    // There was no sitemap to copy.
    assert!(!scratch.path().join("2/sitemap/meta.json").exists());
    drop(copy.rebuild(&ContentTypes::default()).unwrap());
    let other = application::index::IndexBuild {
        commit: domain::repository::CommitId::from_bytes([7; 20]),
        ..build(INDEX_SCHEMA_VERSION)
    };
    built(&copy, &other).unwrap();
    assert_ne!(snapshot(&copy.open().unwrap()).unwrap(), before);
    assert_eq!(snapshot(&first.open().unwrap()).unwrap(), before);
    assert_eq!(numbers(scratch.path()), [1, 2]);
}

#[test]
fn a_copy_has_the_sitemap_unless_somebody_writes_that() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    let first = filled(&indexes);
    let sitemap = SiteSitemap::new(&first);
    write(&sitemap, 1, 2);
    let copied = |from: &SiteIndex| {
        let copy = indexes.beside(Some(from)).unwrap();
        assert!(copy.open().is_ok());
        SiteSitemap::new(&copy)
    };
    let copy = copied(&first);
    assert_eq!(whole(&copy, 2), Some(1));
    write(&copy, 2, 2);
    assert_eq!((whole(&copy, 2), whole(&sitemap, 2)), (Some(2), Some(1)));
    let writing = sitemap.write().unwrap();
    assert!(copied(&first).made().unwrap().is_none());
    drop(writing);
}

#[test]
fn no_copy_is_made_while_somebody_writes_or_of_what_is_gone() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    let first = filled(&indexes);
    let writing = first.rebuild(&ContentTypes::default()).unwrap();
    let error = indexes.beside(Some(&first)).unwrap_err();
    assert_eq!(error, IndexError::InUse);
    drop(writing);
    let gone = SiteIndex::new(scratch.path().join("gone"));
    let error = indexes.beside(Some(&gone)).unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
    // What was begun is removed.
    indexes.take(&first).unwrap();
    indexes.tidy().unwrap();
    assert_eq!(numbers(scratch.path()), [1]);
}

#[test]
fn what_is_neither_present_nor_used_is_removed() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path();
    let indexes = SiteIndexes::new(folder.to_path_buf());
    // What an earlier version left, and one that was stopped.
    for file in ["meta.json", "present.new"] {
        fs::write(folder.join(file), "x").unwrap();
    }
    for name in ["told", "sitemap", "9"] {
        fs::create_dir(folder.join(name)).unwrap();
        fs::write(folder.join(name).join("file"), "x").unwrap();
    }
    let (old, new) = (filled(&indexes), filled(&indexes));
    assert_eq!(numbers(folder), [10, 11, 9]);
    indexes.take(&new).unwrap();
    drop(new);
    indexes.tidy().unwrap();
    let kept = ["10", "11", "folders.lock", "present"].map(str::to_owned);
    assert_eq!(names(folder), BTreeSet::from(kept));
    // A sitemap beside the index is enough to use it.
    let sitemap = SiteSitemap::new(&old);
    let reader = old.open().unwrap();
    let before = snapshot(&reader).unwrap();
    drop(old);
    indexes.tidy().unwrap();
    assert_eq!(numbers(folder), [10, 11]);
    assert_eq!(snapshot(&reader).unwrap(), before);
    assert!(sitemap.made().unwrap().is_none());
    drop((sitemap, reader));
    indexes.tidy().unwrap();
    assert_eq!(numbers(folder), [11]);
    // Whoever was given the present one keeps it when it is no longer that.
    let present = indexes.present().unwrap().unwrap();
    indexes.take(&indexes.beside(None).unwrap()).unwrap();
    indexes.tidy().unwrap();
    assert_eq!(numbers(folder), [11, 12]);
    assert!(present.open().is_ok());
}

#[test]
fn what_says_which_is_present_may_be_damaged() {
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path();
    let indexes = SiteIndexes::new(folder.to_path_buf());
    let index = filled(&indexes);
    let damaged = |indexes: &SiteIndexes| {
        let present = indexes.present();
        matches!(present, Err(IndexError::Damaged { .. }))
    };
    for text in ["", "one", "../1", "7"] {
        fs::write(folder.join("present"), text).unwrap();
        assert!(damaged(&indexes), "{text}");
    }
    // Nothing is removed while nobody can tell which one is present.
    fs::write(folder.join("present"), "one").unwrap();
    let error = indexes.tidy().unwrap_err();
    assert!(matches!(error, IndexError::Damaged { .. }), "{error}");
    assert_eq!(numbers(folder), [1]);
    fs::remove_file(folder.join("present")).unwrap();
    fs::create_dir(folder.join("present")).unwrap();
    assert!(damaged(&indexes));
    assert!(indexes.take(&index).is_err());
    fs::remove_dir(folder.join("present")).unwrap();
    // Taking one puts it right.
    fs::write(folder.join("present"), "one").unwrap();
    indexes.take(&index).unwrap();
    assert!(indexes.present().unwrap().is_some());
}

#[test]
fn a_place_that_is_no_folder_is_an_error() {
    let scratch = tempfile::tempdir().unwrap();
    let place = scratch.path().join("file");
    drop(File::create(&place).unwrap());
    let indexes = SiteIndexes::new(place);
    let error = indexes.beside(None).unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
}

/// Everybody who asks gets an index that is whole and stays, while others are taken and removed.
#[test]
fn the_present_one_is_always_there_while_it_changes() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    let first = filled(&indexes);
    let whole = snapshot(&first.open().unwrap()).unwrap();
    indexes.take(&first).unwrap();
    drop(first);
    std::thread::scope(|scope| {
        let changing = scope.spawn(|| {
            for _ in 0..40 {
                let present = indexes.present().unwrap();
                let next = indexes.beside(present.as_ref()).unwrap();
                indexes.take(&next).unwrap();
                drop((present, next));
                indexes.tidy().unwrap();
            }
        });
        while !changing.is_finished() {
            let present = indexes.present().unwrap().unwrap();
            assert_eq!(snapshot(&present.open().unwrap()).unwrap(), whole);
        }
        changing.join().unwrap();
    });
    // Whoever asked last may have used the one before it.
    indexes.tidy().unwrap();
    assert_eq!(numbers(scratch.path()).len(), 1);
}

/// Between reading which one is present and holding it, another may be taken and this one be removed.
#[test]
fn whoever_asks_at_the_moment_of_a_change_gets_the_next_one() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    indexes.take(&indexes.beside(None).unwrap()).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for _ in 0..4_000 {
                    assert!(indexes.present().unwrap().is_some());
                }
            });
        }
        for _ in 0..200 {
            indexes.take(&indexes.beside(None).unwrap()).unwrap();
            indexes.tidy().unwrap();
        }
    });
}

/// An index for another commit begins as a copy. What cannot be copied is built again, so an empty one is given then.
#[test]
fn what_follows_an_index_is_a_copy_or_empty() {
    let scratch = tempfile::tempdir().unwrap();
    let indexes = SiteIndexes::new(scratch.path().to_path_buf());
    let first = filled(&indexes);
    let copy = indexes.following(&first).unwrap();
    assert_eq!(
        snapshot(&copy.open().unwrap()).unwrap(),
        snapshot(&first.open().unwrap()).unwrap()
    );
    // Whoever opens an index has a lock in its folder, which is none of the copy.
    let locks = |folder: &str| -> Vec<String> {
        let names = names(&scratch.path().join(folder)).into_iter();
        names.filter(|name| name.contains("lock")).collect()
    };
    let untouched = indexes.following(&first).unwrap();
    assert_ne!(locks("1"), [""; 0]);
    assert_eq!(locks("3"), [""; 0]);
    drop(untouched);
    let writing = first.rebuild(&ContentTypes::default()).unwrap();
    let empty = indexes.following(&first).unwrap();
    assert_eq!(empty.open().err(), Some(IndexError::Missing));
    drop(writing);
    // Without a place for it there is none at all.
    fs::remove_file(scratch.path().join("folders.lock")).unwrap();
    fs::create_dir(scratch.path().join("folders.lock")).unwrap();
    let error = indexes.following(&first).unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
    let error = indexes.tidy().unwrap_err();
    assert!(matches!(error, IndexError::Unwritable { .. }), "{error}");
}
