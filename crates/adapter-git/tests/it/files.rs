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
