//! Where a finished sitemap is kept (specs/038-sitemaps-discovery research R1, R2).

use std::io::Read;

use domain::configuration::Fingerprint;
use domain::discovery::SitemapFile;
use domain::policy::ExtensionId;
use jiff::Timestamp;

use crate::index::IndexError;

/// What a stored sitemap was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// The fingerprint of all that it depends on but the time.
    pub key: Fingerprint,
    /// The moment that it is for.
    pub at: Timestamp,
    /// The moment until which it holds: something becomes visible then. `None`: for good.
    pub until: Option<Timestamp>,
    /// How many addresses it has.
    pub entries: u64,
    /// The extensions that it was made without, each with what went wrong.
    pub without: Vec<(ExtensionId, String)>,
}

impl Made {
    /// Whether it may be served at `now` for a site whose sitemap is made for `key`: it is of this site as
    /// it is, and the clock has not gone back behind what it shows.
    #[must_use]
    pub fn is_for(&self, key: &Fingerprint, now: Timestamp) -> bool {
        self.key == *key && self.at <= now
    }
}

/// A stored file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    /// The fingerprint of its text, by which a crawler can tell whether it changed.
    pub tag: Fingerprint,
    /// How many bytes its text has.
    pub length: u64,
}

/// What a store has of a file that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    /// There is no sitemap that may be served.
    NoSitemap,
    /// The sitemap does not have such a file.
    NoFile,
    /// The file.
    File(StoredFile),
}

/// Where the sitemap of a site is stored: in its content index, of which it is no part. A rebuild of
/// the index removes it. Any number of processes may read it, also while it is written.
pub trait SitemapStore {
    /// One writing in progress.
    type Writing: SitemapWriting;

    /// The text of a file, read bit by bit, so that a large one takes no more memory than a small one. It
    /// stays whole when the sitemap is replaced meanwhile.
    type Text: Read + Send + 'static;

    /// What the last sitemap that was committed was made from; `None` when there is none.
    ///
    /// # Errors
    ///
    /// [`IndexError::Missing`] when there is no index, and [`IndexError::Damaged`].
    fn made(&self) -> Result<Option<Made>, IndexError>;

    /// The `file` of the last sitemap that was committed, if that [is for](Made::is_for) `key` at `now`.
    ///
    /// # Errors
    ///
    /// As [`Self::made`].
    fn file(
        &self,
        key: &Fingerprint,
        now: Timestamp,
        file: &SitemapFile,
    ) -> Result<Stored, IndexError>;

    /// The text of `file`, which [`Self::file`] gave with this `tag`; `None` when there is another sitemap by
    /// now, and the file is gone or has another text.
    ///
    /// # Errors
    ///
    /// As [`Self::made`]. Reading it fails when the index is damaged.
    fn text(&self, file: &SitemapFile, tag: &Fingerprint)
    -> Result<Option<Self::Text>, IndexError>;

    /// Starts a new sitemap. Until [`SitemapWriting::commit`], the former one stays as it is, and it does
    /// so for good when this is dropped before.
    ///
    /// # Errors
    ///
    /// [`IndexError::InUse`] while the index is rebuilt or another sitemap is written, in this process or
    /// another, [`IndexError::Missing`] when there is no index of the present schema, and
    /// [`IndexError::Unwritable`].
    fn write(&self) -> Result<Self::Writing, IndexError>;
}

/// A sitemap that is being written.
pub trait SitemapWriting {
    /// Adds `file` with its `text`. Each file is added once, in any order.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`].
    fn put(&mut self, file: &SitemapFile, text: &str) -> Result<(), IndexError>;

    /// Puts what was added, `made` from what it says, in the place of the former sitemap: at once, and so
    /// that it is there after a power failure.
    ///
    /// # Errors
    ///
    /// [`IndexError::Unwritable`], after which the former sitemap is as it was.
    fn commit(self, made: &Made) -> Result<(), IndexError>;
}
