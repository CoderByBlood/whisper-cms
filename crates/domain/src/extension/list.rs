//! The list of a package's files, which is what the publisher signs (research R3).

use std::fmt::{self, Write as _};

use sha2::{Digest as _, Sha256};

use super::{FileRole, PackageLimits, PackagePath};
use crate::configuration::Fingerprint;

/// The SHA-256 of a file. Displayed as 64 lowercase hexadecimal digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Digest([u8; 32]);

impl Digest {
    /// The digest of `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// Reads 64 lowercase hexadecimal digits.
    fn parse(text: &str) -> Option<Self> {
        let mut digest = [0; 32];
        let pairs = text.as_bytes().as_chunks::<2>().0;
        for (byte, pair) in digest.iter_mut().zip(pairs) {
            let [high, low] = *pair;
            *byte = (digit(high)? << 4) | digit(low)?;
        }
        (text.len() == 64).then_some(Self(digest))
    }
}

/// The value of a lowercase hexadecimal digit.
const fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Identifies everything a package holds: the SHA-256 of its list of files. Displayed as `sha256:`
/// and 64 lowercase hexadecimal digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackageFingerprint(Fingerprint);

impl fmt::Display for PackageFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Why there is no list of some files, or a text is none.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileListError {
    /// More files than a package may have.
    #[error("has more than {} files", PackageLimits::FILES)]
    TooMany,
    /// A file is named twice.
    #[error("names `{path}` twice")]
    Duplicate {
        /// The file.
        path: PackagePath,
    },
    /// The list itself, or the signature, which cannot be in the list.
    #[error("must not name `{path}`")]
    NotListable {
        /// The file.
        path: PackagePath,
    },
    /// A line of a text is not as [`FileList::text`] writes it.
    #[error("{reason}")]
    Line {
        /// The line, counted from 1.
        line: usize,
        /// What is wrong, as a sentence.
        reason: &'static str,
    },
}

/// The files of a package with their digests, in the order of their paths. There is exactly one
/// text for a list, in the format of `sha256sum`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileList {
    entries: Vec<(PackagePath, Digest)>,
}

impl FileList {
    /// The most bytes the text of a list can have.
    pub const MAX: usize = PackageLimits::FILES * (64 + 2 + PackagePath::MAX + 1);

    /// The list of `entries`, in any order.
    ///
    /// # Errors
    ///
    /// [`FileListError::TooMany`], [`FileListError::Duplicate`], and
    /// [`FileListError::NotListable`] for the list itself or its signature.
    pub fn new(mut entries: Vec<(PackagePath, Digest)>) -> Result<Self, FileListError> {
        entries.sort();
        let twice = entries
            .iter()
            .zip(entries.iter().skip(1))
            .find(|((a, _), (b, _))| a == b);
        if entries.len() > PackageLimits::FILES {
            Err(FileListError::TooMany)
        } else if let Some(((path, _), _)) = twice {
            Err(FileListError::Duplicate { path: path.clone() })
        } else if let Some((path, _)) = entries.iter().find(|(path, _)| !listable(path)) {
            Err(FileListError::NotListable { path: path.clone() })
        } else {
            Ok(Self { entries })
        }
    }

    /// Reads a list. Only what [`FileList::text`] gives is one: for each file its digest, two
    /// spaces, its path, and a line feed, in the order of the paths' bytes.
    ///
    /// ```
    /// use domain::extension::{Digest, FileList, PackagePath};
    ///
    /// let list = FileList::new(vec![(PackagePath::new("module.wasm")?, Digest::of(b"code"))])?;
    /// assert_eq!(FileList::parse(list.text().as_bytes()), Ok(list));
    /// assert!(FileList::parse(b"anything else").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`FileListError::Line`] for the first line that is wrong, [`FileListError::TooMany`], and
    /// [`FileListError::NotListable`].
    pub fn parse(text: &[u8]) -> Result<Self, FileListError> {
        let mut entries: Vec<(PackagePath, Digest)> = Vec::new();
        for (index, line) in text.split_inclusive(|byte| *byte == b'\n').enumerate() {
            if index == PackageLimits::FILES {
                return Err(FileListError::TooMany);
            }
            let wrong = |reason| FileListError::Line {
                line: index + 1,
                reason,
            };
            let (path, digest) = entry(line).map_err(wrong)?;
            if entries.last().is_some_and(|(last, _)| *last >= path) {
                return Err(wrong(
                    "the files are not in the order of their names, each once",
                ));
            }
            entries.push((path, digest));
        }
        Self::new(entries)
    }

    /// The one text of this list.
    #[must_use]
    pub fn text(&self) -> String {
        self.entries
            .iter()
            .fold(String::new(), |mut text, (path, digest)| {
                let _ = writeln!(text, "{digest}  {path}");
                text
            })
    }

    /// Identifies the package.
    #[must_use]
    pub fn fingerprint(&self) -> PackageFingerprint {
        PackageFingerprint(Fingerprint::of(self.text().as_bytes()))
    }

    /// The files and their digests, in order.
    pub fn iter(&self) -> impl Iterator<Item = &(PackagePath, Digest)> {
        self.entries.iter()
    }

    /// How many files there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The digest of the file at `path`, if the list names it.
    #[must_use]
    pub fn digest(&self, path: &PackagePath) -> Option<&Digest> {
        self.entries
            .binary_search_by(|(listed, _)| listed.cmp(path))
            .ok()
            .and_then(|index| self.entries.get(index))
            .map(|(_, digest)| digest)
    }
}

/// Whether a list may name the file at `path`.
fn listable(path: &PackagePath) -> bool {
    !matches!(path.role(), Some(FileRole::List | FileRole::Signature))
}

/// Reads one line, with its line feed.
fn entry(line: &[u8]) -> Result<(PackagePath, Digest), &'static str> {
    let text = std::str::from_utf8(line).or(Err("the line is not text"))?;
    let text = text
        .strip_suffix('\n')
        .ok_or("the line does not end with a line feed")?;
    let (digest, path) = text
        .split_once("  ")
        .ok_or("the line is not a digest, two spaces, and a name")?;
    let digest =
        Digest::parse(digest).ok_or("the digest is not 64 hexadecimal digits in small letters")?;
    PackagePath::new(path)
        .map(|path| (path, digest))
        .or(Err("the name cannot be one of a package's file"))
}
