//! The entries of a sitemap, put into its files (specs/038-sitemaps-discovery research R3).

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use domain::configuration::BaseAddress;
use domain::discovery::{
    Entry, MAX_FILE_ENTRIES, Section, SitemapFile, SitemapWriter, sitemap_index,
};

use super::ports::{Made, SitemapWriting};
use crate::index::IndexError;

/// The files of a sitemap that is being written. Each goes to the store as soon as it is full.
pub struct Files<'a, W> {
    writing: W,
    base: &'a BaseAddress,
    /// The entries, while all of them may fit into one file.
    waiting: Option<Vec<(Section, Entry)>>,
    /// The last file of each section that can still get entries, with its number.
    open: BTreeMap<Section, (NonZeroU32, SitemapWriter)>,
    /// The files that are in the store.
    parts: Vec<SitemapFile>,
    entries: u64,
}

impl<'a, W: SitemapWriting> Files<'a, W> {
    /// The files of the site at `base`, put into `writing`.
    pub const fn new(writing: W, base: &'a BaseAddress) -> Self {
        Self {
            writing,
            base,
            waiting: Some(Vec::new()),
            open: BTreeMap::new(),
            parts: Vec::new(),
            entries: 0,
        }
    }

    /// How many entries there are so far.
    pub const fn entries(&self) -> u64 {
        self.entries
    }

    /// Adds `entry` to `section`. The entries of a section follow each other, but those of
    /// [`Section::Site`] can come at any time.
    ///
    /// # Errors
    ///
    /// Those of [`SitemapWriting::put`].
    pub fn add(&mut self, section: Section, entry: Entry) -> Result<(), IndexError> {
        self.entries += 1;
        let Some(waiting) = &mut self.waiting else {
            return self.put(section, &entry);
        };
        waiting.push((section, entry));
        if waiting.len() > MAX_FILE_ENTRIES {
            self.split()?;
        }
        Ok(())
    }

    /// Puts what waited into the files of its sections.
    fn split(&mut self) -> Result<(), IndexError> {
        let waited = self.waiting.take().unwrap_or_default();
        let mut waited = waited.into_iter();
        waited.try_for_each(|(section, entry)| self.put(section, &entry))
    }

    fn put(&mut self, section: Section, entry: &Entry) -> Result<(), IndexError> {
        // The section before this one is at its end.
        let kept = |open: &Section| *open == section || *open == Section::Site;
        let done: Vec<_> = self.open.extract_if(.., |open, _| !kept(open)).collect();
        for (section, (number, file)) in done {
            self.store(section, number, file)?;
        }
        let first = || (NonZeroU32::MIN, SitemapWriter::default());
        let (number, file) = self.open.entry(section.clone()).or_insert_with(first);
        if !file.push(entry) {
            let mut next = SitemapWriter::default();
            // An empty file takes every entry.
            let _ = next.push(entry);
            let full = (*number, std::mem::replace(file, next));
            *number = number.saturating_add(1);
            self.store(section, full.0, full.1)?;
        }
        Ok(())
    }

    /// Stores `file`, which is that of `section` with `number`.
    fn store(
        &mut self,
        section: Section,
        number: NonZeroU32,
        file: SitemapWriter,
    ) -> Result<(), IndexError> {
        let part = SitemapFile::Part { section, number };
        let stored = self.writing.put(&part, &file.finish());
        stored.map(|()| self.parts.push(part))
    }

    /// Stores what is left and `sitemap.xml`, and puts all of it in the place of the former sitemap.
    /// Gives the number of files.
    ///
    /// # Errors
    ///
    /// Those of [`SitemapWriting`].
    pub fn finish(mut self, made: &Made) -> Result<usize, IndexError> {
        if let Some(waiting) = &self.waiting {
            let mut whole = SitemapWriter::default();
            // Few long addresses can have more bytes than one file may have.
            if waiting.iter().all(|(_, entry)| whole.push(entry)) {
                self.writing.put(&SitemapFile::Whole, &whole.finish())?;
                return self.writing.commit(made).map(|()| 1);
            }
            self.split()?;
        }
        for (section, (number, file)) in std::mem::take(&mut self.open) {
            self.store(section, number, file)?;
        }
        self.parts.sort();
        let index = sitemap_index(&self.parts, self.base);
        self.writing.put(&SitemapFile::Whole, &index)?;
        self.writing.commit(made).map(|()| self.parts.len() + 1)
    }
}
