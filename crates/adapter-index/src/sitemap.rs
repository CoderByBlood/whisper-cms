//! The sitemap, in an index of its own in the folder of the content index: so it can be written while the
//! content changes, and the other way round (specs/039-live-content-updates research R6).

use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use application::discovery::{Made, SitemapStore, SitemapWriting, Stored, StoredFile};
use application::index::{
    IndexError, decode_made, decode_sitemap_file, encode_made, encode_sitemap_file,
};
use domain::configuration::Fingerprint;
use domain::discovery::SitemapFile;
use jiff::Timestamp;
use tantivy::directory::OwnedBytes;
use tantivy::merge_policy::NoMergePolicy;
use tantivy::{IndexWriter, TantivyDocument};

use crate::given::{GIVEN, GivenWords};
use crate::layout::{Layout, Record, record_key, stored_record};
use crate::lists::Lists;
use crate::rebuild::{unwritable, writer};
use crate::store::SiteIndex;

/// The memory in which a writing collects files before it writes them: the least that `tantivy` takes.
const MEMORY: usize = 15_000_000;

/// The most bytes of a text that one record has: a file is sent record by record, and an answer has no more of
/// it in memory.
const PIECE: usize = 16 * 1024;

/// The key of the record of the sitemap's file `name`.
fn file_key(name: &str) -> Vec<u8> {
    record_key(Record::Sitemap, name.as_bytes())
}

/// The key of the piece `number` of that file's text. No name holds a NUL.
fn piece_key(name: &str, number: u32) -> Vec<u8> {
    [&file_key(name), &[0][..], &number.to_be_bytes()].concat()
}

/// A committed state, and what is there of it.
struct Opened {
    committed: Vec<u8>,
    lists: Arc<Lists>,
}

/// The folder of the sitemap in that of the content index.
const FOLDER: &str = "sitemap";

/// Copies the sitemap beside `from`, if there is one that nobody writes, to that beside `to`. Without it, or with only a
/// part of it, the sitemap is made again.
pub fn copy(from: &SiteIndex, to: &SiteIndex) {
    drop(from.within(FOLDER).copy_to(&to.within(FOLDER)));
}

/// The sitemap beside a [`SiteIndex`], with whose folder it goes. It keeps the committed state open that it read last, and
/// opens another one once there is one.
pub struct SiteSitemap {
    index: SiteIndex,
    opened: Mutex<Option<Opened>>,
}

impl std::fmt::Debug for SiteSitemap {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteSitemap")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

impl SiteSitemap {
    /// The sitemap beside `index`. Does no I/O.
    #[must_use]
    pub fn new(index: &SiteIndex) -> Self {
        Self {
            index: index.within(FOLDER),
            opened: Mutex::new(None),
        }
    }

    /// The state that is committed now, if there is one.
    fn current(&self) -> Result<Option<Arc<Lists>>, IndexError> {
        let mut opened = self.opened.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(committed) = self.index.committed()? else {
            return Ok(None);
        };
        if let Some(opened) = opened.as_ref().filter(|last| last.committed == committed) {
            return Ok(Some(opened.lists.clone()));
        }
        // What was open is closed first, so that Windows can remove its files.
        *opened = None;
        let (committed, lists) = self.index.settled(SiteIndex::lists)?;
        let lists = Arc::new(lists);
        *opened = Some(Opened {
            committed,
            lists: lists.clone(),
        });
        Ok(Some(lists))
    }
}

/// What `lists` have of the sitemap's file `name`.
fn file(lists: &Lists, name: &str) -> Result<Option<StoredFile>, IndexError> {
    let record = lists.record(&file_key(name));
    record.and_then(|record| {
        record
            .map(|record| decode_sitemap_file(&record))
            .transpose()
    })
}

/// The text of a file of the sitemap. It keeps the state open that it is in.
pub struct SiteSitemapText {
    lists: Arc<Lists>,
    name: String,
    /// The number of the next piece.
    next: u32,
    /// What is not yet given of the last one.
    piece: OwnedBytes,
    /// How many bytes are not yet read.
    left: u64,
}

impl std::fmt::Debug for SiteSitemapText {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteSitemapText")
            .field("name", &self.name)
            .field("left", &self.left)
            .finish_non_exhaustive()
    }
}

impl Read for SiteSitemapText {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if !self.piece.is_empty() || self.left == 0 {
            return self.piece.read(bytes);
        }
        let piece = self.lists.record(&piece_key(&self.name, self.next));
        piece.map_err(io::Error::other).and_then(|piece| {
            // Without a piece that must be there, the text ends too soon, which whoever reads it finds.
            self.piece = piece.unwrap_or_else(OwnedBytes::empty);
            self.next += 1;
            self.left = self.left.saturating_sub(self.piece.len() as u64);
            self.piece.read(bytes)
        })
    }
}

/// What `lists` say the sitemap in them was made from.
fn made(lists: &Lists) -> Result<Option<Made>, IndexError> {
    let record = lists.record(&record_key(Record::Made, &[]));
    record.and_then(|record| record.map(|record| decode_made(&record)).transpose())
}

impl SitemapStore for SiteSitemap {
    type Writing = SiteSitemapWriting;
    type Text = SiteSitemapText;

    fn made(&self) -> Result<Option<Made>, IndexError> {
        self.current()
            .and_then(|lists| lists.map_or(Ok(None), |lists| made(&lists)))
    }

    fn file(
        &self,
        key: &Fingerprint,
        now: Timestamp,
        wanted: &SitemapFile,
    ) -> Result<Stored, IndexError> {
        self.current().and_then(|lists| {
            let Some(lists) = lists else {
                return Ok(Stored::NoSitemap);
            };
            let there = made(&lists).map(|made| made.is_some_and(|made| made.is_for(key, now)));
            there.and_then(|there| {
                if !there {
                    return Ok(Stored::NoSitemap);
                }
                file(&lists, &wanted.name()).map(|file| file.map_or(Stored::NoFile, Stored::File))
            })
        })
    }

    fn text(
        &self,
        wanted: &SitemapFile,
        tag: &Fingerprint,
    ) -> Result<Option<SiteSitemapText>, IndexError> {
        let name = wanted.name();
        self.current().and_then(|lists| {
            let Some(lists) = lists else {
                return Ok(None);
            };
            file(&lists, &name).map(|file| {
                file.filter(|file| file.tag == *tag)
                    .map(|file| SiteSitemapText {
                        lists,
                        name,
                        next: 0,
                        piece: OwnedBytes::empty(),
                        left: file.length,
                    })
            })
        })
    }

    fn write(&self) -> Result<SiteSitemapWriting, IndexError> {
        let folder = self.index.folder();
        let (index, lock) = self.index.to_write()?;
        index.tokenizers().register(GIVEN, GivenWords);
        writer(&index, MEMORY)
            .and_then(|writer| {
                writer.set_merge_policy(Box::new(NoMergePolicy));
                // A writing that was killed may have left a file with a name that this one needs.
                drop(writer.garbage_collect_files().wait());
                // The former files go with the commit that brings the new ones.
                writer.delete_all_documents().map(|_| writer)
            })
            .map_err(unwritable(folder))
            .map(|writer| SiteSitemapWriting {
                writer,
                layout: Layout::new().1,
                folder: folder.to_path_buf(),
                _lock: lock,
            })
    }
}

/// A sitemap that is written beside a [`SiteIndex`]. While it lives, no other one can be.
pub struct SiteSitemapWriting {
    writer: IndexWriter,
    layout: Layout,
    folder: PathBuf,
    /// Held until the writer is gone.
    _lock: File,
}

impl std::fmt::Debug for SiteSitemapWriting {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SiteSitemapWriting")
            .finish_non_exhaustive()
    }
}

impl SiteSitemapWriting {
    fn add(&self, key: &[u8], record: &[u8]) -> Result<(), IndexError> {
        let mut document = TantivyDocument::default();
        document.add_bytes(self.layout.key, key);
        document.add_bytes(self.layout.record, &stored_record(record));
        let added = self.writer.add_document(document);
        added.map(drop).map_err(unwritable(&self.folder))
    }
}

impl SitemapWriting for SiteSitemapWriting {
    fn put(&mut self, file: &SitemapFile, text: &str) -> Result<(), IndexError> {
        let name = file.name();
        let stored = StoredFile {
            tag: Fingerprint::of(text.as_bytes()),
            length: text.len() as u64,
        };
        let mut pieces = (0..).zip(text.as_bytes().chunks(PIECE));
        pieces
            .try_for_each(|(number, piece)| self.add(&piece_key(&name, number), piece))
            .and_then(|()| self.add(&file_key(&name), &encode_sitemap_file(&stored)))
    }

    fn commit(mut self, made: &Made) -> Result<(), IndexError> {
        let failed = unwritable(&self.folder);
        self.add(&record_key(Record::Made, &[]), &encode_made(made))
            .and_then(|()| self.writer.commit().map(drop).map_err(failed))
            .map(|()| {
                // The new sitemap is there. Files that cannot be removed now are by a later writing.
                drop(self.writer.garbage_collect_files().wait());
                drop(self.writer.wait_merging_threads());
            })
    }
}
