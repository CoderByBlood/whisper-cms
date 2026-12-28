//! Contract tests of `CommitFiles` (specs/018-server-runtime FR-016, research R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::io::Read;
use std::path::PathBuf;

use adapter_git::CommitFiles;
use application::serving::{MediaError, MediaFile, SiteFiles as _};
use domain::repository::{BlobId, CommitId, EntryKind};
use testkit::conformance::site_files::{ENTRIES, check, served_path};

use crate::objects::{id, loose, writable};
use crate::support::GitFixture;

/// A repository with one commit of the suite's entries, and a folder to deliver from.
struct Media {
    fixture: GitFixture,
    commit: CommitId,
    cache: PathBuf,
}

impl Media {
    fn new() -> Self {
        let fixture = GitFixture::default();
        let source = fixture.source_path();
        let git = |arguments: &[&str]| fixture.git.run(&source, arguments).unwrap();
        // Git on macOS would otherwise compose the names it is given.
        let _ = git(&["config", "core.precomposeUnicode", "false"]);
        for (path, kind, bytes) in ENTRIES {
            let mode = match kind {
                EntryKind::ExecutableFile => "100755",
                EntryKind::Link => "120000",
                EntryKind::Submodule => "160000",
                EntryKind::File | EntryKind::Directory => "100644",
            };
            let object = if kind == EntryKind::Submodule {
                "1".repeat(40)
            } else {
                let file = fixture.scratch.path().join("bytes");
                fs::write(&file, bytes).unwrap();
                let file = file.to_str().unwrap();
                git(&["hash-object", "-w", "--no-filters", file])
            };
            let entry = format!("{mode},{object},{path}");
            let _ = git(&["update-index", "--add", "--cacheinfo", &entry]);
        }
        let _ = git(&["commit", "--quiet", "--message", "media"]);
        let commit = fixture.git.head(&source, "main").unwrap();
        let cache = fixture.scratch.path().join("site/cache/media");
        Self {
            fixture,
            commit,
            cache,
        }
    }

    fn open(&self) -> Result<CommitFiles, MediaError> {
        CommitFiles::open(&self.fixture.source_path(), &self.commit, &self.cache)
    }

    /// The names in the folder that files are delivered from.
    fn cached(&self) -> Vec<String> {
        fs::read_dir(&self.cache)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

fn found(media: &CommitFiles, path: &str) -> MediaFile {
    media.find(&served_path(path).unwrap()).unwrap().unwrap()
}

fn read(media: &CommitFiles, file: &MediaFile) -> Vec<u8> {
    let mut bytes = Vec::new();
    media.open(file).unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn it_conforms_whether_the_files_are_packed_or_not() {
    let media = Media::new();
    assert_eq!(check(&media.open().unwrap()), Ok(()));
    let source = media.fixture.source_path();
    let _ = media
        .fixture
        .git
        .run(&source, &["gc", "--quiet", "--prune=now"]);
    assert_eq!(check(&media.open().unwrap()), Ok(()));
}

#[test]
fn files_are_the_commit_s_whatever_is_checked_out() {
    let media = Media::new();
    let source = media.fixture.source_path();
    let files = media.open().unwrap();
    fs::create_dir_all(source.join("media")).unwrap();
    fs::write(source.join("media/a.jpg"), "edited").unwrap();
    fs::write(source.join("media/new.jpg"), "new").unwrap();
    let file = found(&files, "media/a.jpg");
    assert_eq!(read(&files, &file), ENTRIES[0].2);
    assert_eq!(files.find(&served_path("media/new.jpg").unwrap()), Ok(None));
    // Nothing is written before it is asked for, and two files with the same bytes are one.
    assert_eq!(media.cached(), [file.blob.to_string()]);
    let _ = read(&files, &found(&files, "media/2026/copy.jpg"));
    assert_eq!(media.cached().len(), 1);
}

#[test]
fn what_an_earlier_server_left_is_removed_and_what_is_damaged_made_again() {
    let media = Media::new();
    let files = media.open().unwrap();
    let file = found(&files, "media/a.jpg");
    assert_eq!(read(&files, &file), ENTRIES[0].2);
    fs::write(media.cache.join("left.new"), "left").unwrap();
    let files = media.open().unwrap();
    assert_eq!(media.cached(), [] as [String; 0]);

    // Cut off while the server runs, and then removed with its folder.
    fs::write(media.cache.join(file.blob.to_string()), "the").unwrap();
    assert_eq!(read(&files, &file), ENTRIES[0].2);
    fs::remove_dir_all(media.cache.parent().unwrap()).unwrap();
    assert_eq!(read(&files, &file), ENTRIES[0].2);
}

/// Commits `bytes` as `media/a.jpg`, and gives the commit.
fn change(media: &Media, bytes: &str) -> CommitId {
    let source = media.fixture.source_path();
    let git = |arguments: &[&str]| media.fixture.git.run(&source, arguments).unwrap();
    let file = media.fixture.scratch.path().join("changed");
    fs::write(&file, bytes).unwrap();
    let object = git(&["hash-object", "-w", "--no-filters", file.to_str().unwrap()]);
    let entry = format!("100644,{},media/a.jpg", object.trim());
    let _ = git(&["update-index", "--add", "--cacheinfo", &entry]);
    let _ = git(&["commit", "--quiet", "--message", bytes]);
    media.fixture.git.head(&source, "main").unwrap()
}

#[test]
fn the_files_of_two_commits_are_side_by_side_and_what_is_written_stays_in_use() {
    let media = Media::new();
    // What the fixture has in it is in two files.
    let former = { media.open().unwrap() }.at(&change(&media, "former"));
    let former = former.unwrap();
    let (first, other) = (
        found(&former, "media/a.jpg"),
        found(&former, "media/run.sh"),
    );
    let _ = (read(&former, &first), read(&former, &other));
    let written = fs::metadata(media.cache.join(other.blob.to_string())).unwrap();

    let later = former.at(&change(&media, "changed")).unwrap();
    let second = found(&later, "media/a.jpg");
    assert_eq!(read(&later, &second), b"changed");
    // Who still answers from the former commit has its files.
    assert_eq!(found(&former, "media/a.jpg"), first);
    assert_eq!(read(&former, &first), b"former");
    // What is in both was not written again.
    assert_eq!(found(&later, "media/run.sh"), other);
    let again = fs::metadata(media.cache.join(other.blob.to_string())).unwrap();
    assert_eq!(again.modified().unwrap(), written.modified().unwrap());
    assert_eq!(media.cached().len(), 3);

    // Only what the later one has stays, and the former one has its own written again.
    later.tidy().unwrap();
    let mut cached = media.cached();
    cached.sort();
    let mut kept = [second.blob.to_string(), other.blob.to_string()];
    kept.sort();
    assert_eq!(cached, kept);
    assert_eq!(read(&former, &first), b"former");
}

#[test]
fn the_folder_does_not_grow_with_the_commits() {
    let media = Media::new();
    let mut files = media.open().unwrap();
    for number in 0..100 {
        let bytes = number.to_string();
        files = files.at(&change(&media, &bytes)).unwrap();
        let file = found(&files, "media/a.jpg");
        assert_eq!(read(&files, &file), bytes.as_bytes());
        if number % 20 == 0 {
            files.tidy().unwrap();
        }
        assert!(media.cached().len() <= 20, "{number}");
    }
    files.tidy().unwrap();
    assert_eq!(media.cached().len(), 1);
}

#[test]
fn what_cannot_be_tidied_is_an_error() {
    let media = Media::new();
    let files = media.open().unwrap();
    let absent = CommitId::from_bytes([9; 20]);
    let error = files.at(&absent).unwrap().tidy().unwrap_err();
    assert!(matches!(error, MediaError::Damaged { .. }), "{error:?}");
    fs::remove_dir_all(&media.cache).unwrap();
    let error = files.tidy().unwrap_err();
    assert!(
        matches!(&error, MediaError::Unwritable { path, .. } if *path == media.cache),
        "{error:?}"
    );
    fs::remove_dir_all(media.fixture.source_path().join(".git")).unwrap();
    let error = files.at(&media.commit).unwrap_err();
    assert!(matches!(error, MediaError::Damaged { .. }), "{error:?}");
}

#[test]
fn a_folder_that_cannot_be_written_is_named() {
    let media = Media::new();
    let files = media.open().unwrap();
    let file = found(&files, "media/a.jpg");
    fs::remove_dir_all(&media.cache).unwrap();
    fs::write(&media.cache, "a file").unwrap();
    let error = files.open(&file).unwrap_err();
    assert!(
        matches!(&error, MediaError::Unwritable { path, .. } if path.starts_with(&media.cache)),
        "{error:?}"
    );
    let error = media.open().unwrap_err();
    assert!(
        matches!(&error, MediaError::Unwritable { path, .. } if *path == media.cache),
        "{error:?}"
    );
}

#[test]
fn a_repository_that_cannot_be_read_is_an_error() {
    let mut media = Media::new();
    let files = media.open().unwrap();
    let file = found(&files, "media/a.jpg");
    let path = served_path("media/a.jpg").unwrap();
    let damaged = |error: &MediaError| matches!(error, MediaError::Damaged { .. });
    let source = media.fixture.source_path();

    let blob = loose(&source, &file.blob.to_string());
    writable(&blob);
    fs::write(&blob, "damaged").unwrap();
    assert!(damaged(&files.find(&path).unwrap_err()));
    assert!(damaged(&files.open(&file).unwrap_err()));
    let absent = MediaFile {
        blob: BlobId::from_bytes([9; 20]),
        size: 1,
    };
    assert!(damaged(&files.open(&absent).unwrap_err()));

    let tree = loose(&source, &id(&media.fixture, &source, "main:media"));
    writable(&tree);
    fs::write(&tree, "damaged").unwrap();
    assert!(damaged(&files.find(&path).unwrap_err()));
    fs::remove_dir_all(source.join(".git")).unwrap();
    assert!(damaged(&media.open().unwrap_err()));
    media.cache = source;
    assert!(media.open().is_err());
}
