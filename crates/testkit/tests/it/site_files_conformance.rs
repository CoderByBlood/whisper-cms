//! The `SiteFiles` conformance suite against its fake, and against implementations that break each
//! rule, which the suite must reject (specs/018-server-runtime contracts/library-api.md).

use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex, PoisonError};

use application::serving::{MediaError, MediaFile, SiteFiles};
use domain::media::ServedPath;
use domain::repository::{BlobId, EntryKind};
use testkit::conformance::site_files::{ENTRIES, check, served_path};
use testkit::fakes::FakeSiteFiles;

fn fake() -> FakeSiteFiles {
    ENTRIES
        .iter()
        .fold(FakeSiteFiles::default(), |fake, (path, kind, bytes)| {
            fake.with(path, *kind, bytes)
        })
}

#[test]
fn the_fake_passes() {
    assert_eq!(check(&fake()), Ok(()));
}

#[test]
fn a_failing_fake_fails_every_call() {
    let error = MediaError::Damaged {
        reason: "broken".to_owned(),
    };
    let failing = fake().failing(error.clone());
    let path = served_path("media/a.jpg").into_iter();
    let found: Vec<_> = path.map(|path| failing.find(&path)).collect();
    assert_eq!(found, [Err(error.clone())]);
    let file = MediaFile {
        blob: BlobId::from_bytes([1; 20]),
        size: 1,
    };
    assert_eq!(failing.open(&file).err(), Some(error));
    assert!(check(&failing).is_err());
}

/// The rule that a [`Broken`] breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    WrongSize,
    BlobOfThePath,
    OneBlob,
    FollowsLinks,
    LosesTheEnd,
    IgnoresSeeks,
    SharesThePlace,
    InventsBlobs,
    ExactNames,
    OnlyMedia,
}

/// Breaks one rule on purpose, and leaves the rest to the fake.
struct Broken {
    inner: FakeSiteFiles,
    rule: Rule,
    shared: Arc<Mutex<Cursor<Vec<u8>>>>,
}

/// An open file that ignores seeks or reads from a place shared with others.
enum BrokenFile {
    Own(Cursor<Vec<u8>>, bool),
    Shared(Arc<Mutex<Cursor<Vec<u8>>>>),
}

impl Read for BrokenFile {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Own(file, _) => file.read(buffer),
            Self::Shared(file) => {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                file.read(buffer)
            }
        }
    }
}

impl Seek for BrokenFile {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Own(file, true) => file.seek(to),
            Self::Own(..) => Ok(0),
            Self::Shared(file) => {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                file.seek(to)
            }
        }
    }
}

impl Broken {
    /// The blob of the fake's file that `file` stands for.
    fn original(&self, file: &MediaFile) -> Option<MediaFile> {
        ENTRIES
            .iter()
            .filter_map(|(path, ..)| served_path(path))
            .find(|path| self.find(path).ok().flatten().as_ref() == Some(file))
            .and_then(|path| self.inner.find(&path).ok().flatten())
    }
}

impl SiteFiles for Broken {
    type File = BrokenFile;

    fn find(&self, path: &ServedPath) -> Result<Option<MediaFile>, MediaError> {
        let found = self.inner.find(path)?;
        let length = u8::try_from(path.to_string().len()).unwrap_or(u8::MAX);
        Ok(match self.rule {
            Rule::WrongSize => found.map(|file| MediaFile {
                size: file.size + 1,
                ..file
            }),
            Rule::BlobOfThePath => found.map(|file| MediaFile {
                blob: BlobId::from_bytes([length; 20]),
                ..file
            }),
            Rule::OneBlob => found.map(|file| MediaFile {
                blob: BlobId::from_bytes([9; 20]),
                ..file
            }),
            Rule::FollowsLinks if path.to_string() == "media/link.jpg" => {
                served_path("media/a.jpg").and_then(|path| self.inner.find(&path).ok().flatten())
            }
            Rule::ExactNames => found.filter(|_| path.path().as_str().is_ascii()),
            Rule::OnlyMedia => found.filter(|_| path.to_string().starts_with("media/")),
            _ => found,
        })
    }

    fn open(&self, file: &MediaFile) -> Result<BrokenFile, MediaError> {
        let original = self.original(file).unwrap_or_else(|| file.clone());
        let opened = self.inner.open(&original);
        if self.rule == Rule::InventsBlobs {
            return Ok(BrokenFile::Own(opened.unwrap_or_default(), true));
        }
        let mut bytes = opened?.into_inner();
        if self.rule == Rule::LosesTheEnd {
            bytes.pop();
        }
        if self.rule == Rule::SharesThePlace {
            let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if shared.get_ref() != &bytes {
                *shared = Cursor::new(bytes);
            }
            return Ok(BrokenFile::Shared(Arc::clone(&self.shared)));
        }
        let seeks = self.rule != Rule::IgnoresSeeks;
        Ok(BrokenFile::Own(Cursor::new(bytes), seeks))
    }
}

#[test]
fn an_implementation_breaking_any_rule_fails_with_a_message() {
    for (rule, message) in [
        (Rule::WrongSize, "found with its size"),
        (Rule::BlobOfThePath, "must have the same blob"),
        (Rule::OneBlob, "must have different blobs"),
        (Rule::FollowsLinks, "must not be found"),
        (Rule::LosesTheEnd, "opened again must read"),
        (Rule::IgnoresSeeks, "from any of its bytes"),
        (Rule::SharesThePlace, "a place of its own"),
        (Rule::InventsBlobs, "refused as damaged"),
        (Rule::ExactNames, "by its composed name"),
        (Rule::OnlyMedia, "an asset of a theme must be found"),
    ] {
        let broken = Broken {
            inner: fake(),
            rule,
            shared: Arc::default(),
        };
        let found = check(&broken).err().unwrap_or_default();
        assert!(found.contains(message), "{rule:?}: {found}");
    }
}

#[test]
fn the_suite_s_commit_has_every_kind_of_entry() {
    let kinds = |wanted| ENTRIES.iter().any(|(_, kind, _)| *kind == wanted);
    assert!(kinds(EntryKind::Link) && kinds(EntryKind::Submodule));
    assert!(served_path("content/posts/a.md").is_none());
}
