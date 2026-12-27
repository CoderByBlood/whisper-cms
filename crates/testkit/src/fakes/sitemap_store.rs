//! The in-memory fake of the `SitemapStore` port: the sitemap in a [`FakeIndexStore`].

use std::collections::BTreeMap;
use std::io::Cursor;

use application::discovery::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
use application::index::IndexError;
use domain::configuration::Fingerprint;
use domain::discovery::SitemapFile;
use jiff::Timestamp;

use super::FakeIndexStore;
use super::index_store::Shared;

/// A sitemap: what it was made from, and its files.
#[derive(Clone, Debug)]
pub(super) struct StoredSitemap {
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

impl Shared {
    /// One more step of writing a sitemap.
    fn step(&mut self) -> Result<(), IndexError> {
        let Some(steps) = &mut self.sitemap_steps else {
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
        self.lock().sitemap_steps = Some(steps);
        self
    }

    /// A store whose sitemap cannot be read, though its index can.
    #[must_use]
    pub fn damaged_sitemap(self) -> Self {
        self.lock().sitemap_damaged = true;
        self
    }

    /// Removes the sitemap, as a rebuild of the index does.
    pub fn remove_sitemap(&self) {
        let committed = &mut self.lock().committed;
        *committed = { committed.take() }.map(|committed| committed.with_sitemap(None));
    }

    /// The name and the text of each file of the sitemap, in the order of their names; none without one.
    #[must_use]
    pub fn sitemap_files(&self) -> BTreeMap<String, String> {
        let shared = self.lock();
        let committed = shared.committed.as_ref();
        let sitemap = committed.and_then(|committed| committed.sitemap.as_ref());
        let files = sitemap.into_iter().flat_map(|sitemap| &sitemap.files);
        files
            .map(|(file, stored)| (file.name(), stored.clone()))
            .collect()
    }

    /// What `read` gives of the sitemap, if there is an index.
    fn with_sitemap<T>(
        &self,
        read: impl FnOnce(Option<&StoredSitemap>) -> T,
    ) -> Result<T, IndexError> {
        let shared = self.lock();
        if shared.sitemap_damaged {
            return Err(IndexError::Damaged {
                reason: "the fake was told its sitemap is damaged".to_owned(),
            });
        }
        let committed = shared.committed.as_ref().ok_or(IndexError::Missing)?;
        Ok(read(committed.sitemap.as_ref()))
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
        if shared.rebuilding {
            return Err(IndexError::InUse);
        }
        if shared.committed.is_none() {
            return Err(IndexError::Missing);
        }
        shared.rebuilding = true;
        Ok(FakeSitemapWriting {
            store: self.clone(),
            files: BTreeMap::new(),
        })
    }
}

/// A sitemap that is written into a [`FakeIndexStore`].
#[derive(Debug)]
pub struct FakeSitemapWriting {
    store: FakeIndexStore,
    files: BTreeMap<SitemapFile, String>,
}

impl SitemapWriting for FakeSitemapWriting {
    fn put(&mut self, file: &SitemapFile, text: &str) -> Result<(), IndexError> {
        self.store.lock().step()?;
        self.files.insert(file.clone(), text.to_owned());
        Ok(())
    }

    fn commit(mut self, made: &Made) -> Result<(), IndexError> {
        let files = std::mem::take(&mut self.files);
        let mut shared = self.store.lock();
        shared.step()?;
        let made = made.clone();
        let sitemap = Some(StoredSitemap { made, files });
        shared.committed = { shared.committed.take() }.map(|one| one.with_sitemap(sitemap));
        Ok(())
    }
}

impl Drop for FakeSitemapWriting {
    fn drop(&mut self) {
        self.store.lock().rebuilding = false;
    }
}
