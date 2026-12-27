//! The sitemap as XML, as sitemaps.org describes it (specs/038-sitemaps-discovery research R3).

use super::{Entry, SitemapFile};
use crate::configuration::BaseAddress;
use crate::feed::escape_xml;

/// The most addresses in a file.
pub const MAX_FILE_ENTRIES: usize = 2_000;

/// The most bytes of a file with addresses.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;

const START: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                     <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n";
const END: &str = "</urlset>\n";

/// A file of a sitemap that is being written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SitemapWriter {
    text: String,
    entries: usize,
}

impl Default for SitemapWriter {
    fn default() -> Self {
        Self {
            text: START.to_owned(),
            entries: 0,
        }
    }
}

impl SitemapWriter {
    /// Writes `entry` at the end. `false`, and nothing is written, when the file is full: an empty one
    /// takes every entry.
    ///
    /// ```
    /// # use domain::discovery::{Entry, EntryKind, SitemapWriter};
    /// let entry = Entry::new(EntryKind::Front, "https://example.com/".to_owned(), None)?;
    /// let mut file = SitemapWriter::default();
    /// assert!(file.push(&entry));
    /// assert!(file.finish().contains("<url><loc>https://example.com/</loc></url>"));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn push(&mut self, entry: &Entry) -> bool {
        let changed = entry
            .changed()
            .map(|changed| format!("<lastmod>{changed}</lastmod>"));
        let written = format!(
            "<url><loc>{}</loc>{}</url>\n",
            escape_xml(entry.address()),
            changed.unwrap_or_default()
        );
        let bytes = self.text.len() + written.len() + END.len();
        let fits = self.entries < MAX_FILE_ENTRIES && bytes <= MAX_FILE_BYTES;
        if fits {
            self.text.push_str(&written);
            self.entries += 1;
        }
        fits
    }

    /// How many entries it has.
    #[must_use]
    pub const fn entries(&self) -> usize {
        self.entries
    }

    /// The whole file.
    #[must_use]
    pub fn finish(self) -> String {
        self.text + END
    }
}

/// `sitemap.xml` of a large sitemap: the list of its `files`, under `base`.
///
/// ```
/// # use domain::configuration::BaseAddress;
/// # use domain::discovery::{SitemapFile, sitemap_index};
/// let base = BaseAddress::parse("https://example.com/")?;
/// let index = sitemap_index(&[SitemapFile::Whole], &base);
/// assert!(index.contains("<sitemap><loc>https://example.com/sitemap.xml</loc></sitemap>"));
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn sitemap_index(files: &[SitemapFile], base: &BaseAddress) -> String {
    let files: Vec<String> = files
        .iter()
        .map(|file| {
            let address = escape_xml(&file.written(base));
            format!("<sitemap><loc>{address}</loc></sitemap>\n")
        })
        .collect();
    let files = files.concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
         {files}</sitemapindex>\n"
    )
}
