//! The ports content is read through: the files under `content/`, and the front matter formats
//! (contracts/library-api.md).

use std::path::{Path, PathBuf};

use domain::content::ContentItem;

use crate::configuration::{Node, Position, ReadError};
use crate::repository::Beginning;

/// The format of a content file's front matter, which its first line chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrontMatterFormat {
    /// TOML between two `+++` lines.
    Toml,
    /// YAML between two `---` lines.
    Yaml,
}

impl FrontMatterFormat {
    /// Both formats.
    pub const ALL: [Self; 2] = [Self::Toml, Self::Yaml];

    /// The line that opens and closes front matter: `+++` or `---`.
    #[must_use]
    pub const fn delimiter(self) -> &'static str {
        match self {
            Self::Toml => "+++",
            Self::Yaml => "---",
        }
    }

    /// The format's name: `TOML` or `YAML`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
        }
    }
}

/// Reads front matter into the format-neutral document tree, and writes it.
pub trait FrontMatter {
    /// Parses `text`, the front matter between the delimiters, as `format`. Positions count
    /// lines and characters from the start of `text`. Both formats give the same tree for the
    /// same values: keys in file order; text, whole numbers, decimal numbers, `true` and
    /// `false`, dates and times as written, lists, and tables. YAML gives
    /// [`crate::configuration::Value::Nothing`] for an empty value.
    ///
    /// # Errors
    ///
    /// Every syntax error found, each with its position, in position order. Duplicate keys are
    /// errors in both formats; so are YAML anchors, aliases, tags, merge keys, further
    /// documents, and nesting deeper than 16 levels.
    fn parse(&self, format: FrontMatterFormat, text: &str)
    -> Result<Node, Vec<(Position, String)>>;

    /// The front matter of `item` in `format`, without the delimiter lines, one field a line,
    /// each line ending with a line feed: the fields of [`crate::content::fields`], in their
    /// order. Parsing it gives the values of [`crate::content::document`].
    fn render(&self, format: FrontMatterFormat, item: &ContentItem) -> String;
}

/// What an entry under the content folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// A regular file.
    File,
    /// A symbolic link, or another kind of link; it is never followed.
    Link,
    /// A folder that cannot be read, with the operating system's reason.
    Unreadable(String),
    /// Something else, such as a device or a pipe.
    Other,
}

/// One entry under the content folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEntry {
    /// Its path, relative to the content folder.
    pub path: PathBuf,
    /// What it is.
    pub kind: EntryKind,
}

/// Lists and reads the files under a content folder, without changing anything.
pub trait ContentFiles {
    /// Every entry below `root` that is not a folder, at any depth, in order of path, compared
    /// component by component. Links are listed and never followed; folders that cannot be read
    /// are listed as [`EntryKind::Unreadable`] and not entered.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`] when nothing is at `root`, [`ReadError::IsLink`] when `root` is a
    /// link, and [`ReadError::Unreadable`] when it is not a folder or cannot be read.
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError>;

    /// The bytes of the regular file at `path`, refusing links.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`], [`ReadError::IsLink`], [`ReadError::TooLarge`] when it has more
    /// than `limit` bytes, or [`ReadError::Unreadable`].
    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError>;

    /// The first bytes of the regular file at `path`, at most `most`, and its size, refusing links. The rest of
    /// a large file is not read, if that can be avoided.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotFound`], [`ReadError::IsLink`], or [`ReadError::Unreadable`].
    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError>;
}

/// The formats a site's content files are written in: their front matter, and their bodies
/// (specs/016-content-rendering).
#[derive(Debug)]
pub struct Formats<'a, F, M> {
    /// Reads front matter.
    pub front_matter: &'a F,
    /// Reads bodies.
    pub markup: &'a M,
}

impl<F, M> Clone for Formats<'_, F, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F, M> Copy for Formats<'_, F, M> {}
