//! The in-memory fake of the `SitemapStore` port: the sitemap beside a [`FakeIndexStore`].

use std::collections::BTreeMap;
use std::io::Cursor;

use application::discovery::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
use application::index::IndexError;
use domain::configuration::Fingerprint;
use domain::discovery::SitemapFile;
use jiff::Timestamp;

use super::FakeIndexStore;

/// A sitemap: what it was made from, and its files.
#[derive(Clone, Debug)]
struct StoredSitemap {
    made: Made,
    files: BTreeMap<SitemapFile, String>,
}

/// What a store has of a file with `text`.
#[must_use]
pub fn stored_file(text: &str) -> StoredFile {
    StoredFile {
        tag: Fingerprint::of(text.as_bytes()),
        length: text.len() as u64,
    }
}

/// What a [`FakeIndexStore`] has of its sitemap.
#[derive(Debug, Default)]
pub(super) struct SitemapState {
    stored: Option<StoredSitemap>,
    /// Whether one is being written.
    writing: bool,
    /// How many further steps of writing one succeed, if they are to fail at all.
    steps: Option<usize>,
    /// Whether it cannot be read.
    damaged: bool,
}

impl SitemapState {
    /// One more step of writing a sitemap.
    fn step(&mut self) -> Result<(), IndexError> {
        let Some(steps) = &mut self.steps else {
            return Ok(());
        };
        *steps = steps.checked_sub(1).ok_or_else(|| IndexError::Unwritable {
            path: "fake".into(),
            reason: "the fake was told its sitemap fails".to_owned(),
        })?;
        Ok(())
    }
}

impl FakeIndexStore {
    /// A store in which no sitemap can be written, as when the disk is full.
    #[must_use]
    pub fn failing_sitemap(self) -> Self {
        self.failing_sitemap_after(0)
    }

    /// A store in which `steps` files or commits of a sitemap can be written, and nothing after them.
    #[must_use]
    pub fn failing_sitemap_after(self, steps: usize) -> Self {
        self.lock().sitemap.steps = Some(steps);
        self
    }

    /// A store whose sitemap cannot be read, though its index can.
    #[must_use]
    pub fn damaged_sitemap(self) -> Self {
        self.lock().sitemap.damaged = true;
        self
    }

    /// Removes the sitemap, as somebody who removes its folder does.
    pub fn remove_sitemap(&self) {
        self.lock().sitemap.stored = None;
    }

    /// The name and the text of each file of the sitemap, in the order of their names; none without one.
    #[must_use]
    pub fn sitemap_files(&self) -> BTreeMap<String, String> {
        let shared = self.lock();
        let files = { shared.sitemap.stored.iter() }.flat_map(|sitemap| &sitemap.files);
        files
            .map(|(file, stored)| (file.name(), stored.clone()))
            .collect()
    }

    /// What `read` gives of the sitemap.
    fn with_sitemap<T>(
        &self,
        read: impl FnOnce(Option<&StoredSitemap>) -> T,
    ) -> Result<T, IndexError> {
        let shared = self.lock();
        if shared.sitemap.damaged {
            return Err(IndexError::Damaged {
                reason: "the fake was told its sitemap is damaged".to_owned(),
            });
        }
        Ok(read(shared.sitemap.stored.as_ref()))
    }
}

impl SitemapStore for FakeIndexStore {
    type Writing = FakeSitemapWriting;
    type Text = Cursor<Vec<u8>>;

    fn made(&self) -> Result<Option<Made>, IndexError> {
        self.with_sitemap(|sitemap| sitemap.map(|sitemap| sitemap.made.clone()))
    }

    fn file(
        &self,
        key: &Fingerprint,
        now: Timestamp,
        file: &SitemapFile,
    ) -> Result<Stored, IndexError> {
        self.with_sitemap(|sitemap| {
            sitemap
                .filter(|sitemap| sitemap.made.is_for(key, now))
                .map_or(Stored::NoSitemap, |sitemap| {
                    let found = sitemap.files.get(file).map(|text| stored_file(text));
                    found.map_or(Stored::NoFile, Stored::File)
                })
        })
    }

    fn text(
        &self,
        file: &SitemapFile,
        tag: &Fingerprint,
    ) -> Result<Option<Self::Text>, IndexError> {
        self.with_sitemap(|sitemap| {
            sitemap
                .and_then(|sitemap| sitemap.files.get(file))
                .filter(|text| stored_file(text).tag == *tag)
                .map(|text| Cursor::new(text.clone().into_bytes()))
        })
    }

    fn write(&self) -> Result<FakeSitemapWriting, IndexError> {
        let mut shared = self.lock();
        if shared.sitemap.writing {
            return Err(IndexError::InUse);
        }
        shared.sitemap.writing = true;
        Ok(FakeSitemapWriting {
            store: self.clone(),
            files: BTreeMap::new(),
        })
    }
}

/// A sitemap that is written beside a [`FakeIndexStore`].
#[derive(Debug)]
pub struct FakeSitemapWriting {
    store: FakeIndexStore,
    files: BTreeMap<SitemapFile, String>,
}

impl SitemapWriting for FakeSitemapWriting {
    fn put(&mut self, file: &SitemapFile, text: &str) -> Result<(), IndexError> {
        self.store.lock().sitemap.step()?;
        self.files.insert(file.clone(), text.to_owned());
        Ok(())
    }

    fn commit(mut self, made: &Made) -> Result<(), IndexError> {
        let files = std::mem::take(&mut self.files);
        let mut shared = self.store.lock();
        shared.sitemap.step()?;
        let made = made.clone();
        shared.sitemap.stored = Some(StoredSitemap { made, files });
        Ok(())
    }
}

impl Drop for FakeSitemapWriting {
    fn drop(&mut self) {
        self.store.lock().sitemap.writing = false;
    }
}
