//! The fake of the `MediaFiles` port.

use std::collections::BTreeMap;
use std::io::Cursor;

use application::serving::{MediaError, MediaFile, MediaFiles};
use domain::configuration::Fingerprint;
use domain::media::{MediaPath, same_name};
use domain::repository::{BlobId, EntryKind};

/// Media files in memory.
#[derive(Clone, Debug, Default)]
pub struct FakeMediaFiles {
    entries: BTreeMap<String, (EntryKind, Vec<u8>)>,
    failure: Option<MediaError>,
}

impl FakeMediaFiles {
    /// The same files with an entry of `kind` at `path`, such as `media/a.jpg`.
    #[must_use]
    pub fn with(mut self, path: &str, kind: EntryKind, bytes: &[u8]) -> Self {
        self.entries.insert(path.to_owned(), (kind, bytes.to_vec()));
        self
    }

    /// The same files, of which every call fails with `error`.
    #[must_use]
    pub fn failing(self, error: MediaError) -> Self {
        Self {
            failure: Some(error),
            ..self
        }
    }

    fn check(&self) -> Result<(), MediaError> {
        self.failure.clone().map_or(Ok(()), Err)
    }

    /// Every file that can be delivered, with its bytes.
    fn files(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.entries
            .iter()
            .filter(|(_, (kind, _))| matches!(kind, EntryKind::File | EntryKind::ExecutableFile))
            .map(|(path, (_, bytes))| (path.as_str(), bytes.as_slice()))
    }
}

/// The file with these `bytes`.
pub(super) fn file(bytes: &[u8]) -> MediaFile {
    let digest = Fingerprint::of(bytes);
    let id = digest.as_bytes().first_chunk().copied();
    MediaFile {
        blob: BlobId::from_bytes(id.unwrap_or_default()),
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    }
}

impl MediaFiles for FakeMediaFiles {
    type File = Cursor<Vec<u8>>;

    fn find(&self, path: &MediaPath) -> Result<Option<MediaFile>, MediaError> {
        self.check()?;
        let path = path.to_string();
        let exact = self.files().find(|(at, _)| *at == path);
        Ok(exact
            .or_else(|| self.files().find(|(at, _)| same_name(at, &path)))
            .map(|(_, bytes)| file(bytes)))
    }

    fn open(&self, wanted: &MediaFile) -> Result<Self::File, MediaError> {
        self.check()?;
        self.files()
            .find(|(_, bytes)| file(bytes) == *wanted)
            .map(|(_, bytes)| Cursor::new(bytes.to_vec()))
            .ok_or_else(|| MediaError::Damaged {
                reason: format!("there is no blob {}", wanted.blob),
            })
    }
}
