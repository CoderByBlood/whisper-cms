//! The names of a package's files.

use std::fmt;

use crate::configuration::InvalidValue;

/// The path of a file in a package, such as `assets/css/site.css`: at most [`PackagePath::MAX`]
/// bytes and [`PackagePath::LEVELS`] parts, separated by `/`. A part consists of ASCII letters,
/// digits, `.`, `-`, and `_`, neither begins nor ends with `.`, and is no name that Windows keeps
/// for a device. So every platform holds the file under exactly this name, and showing it cannot
/// control a terminal. Paths are ordered by their bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackagePath(String);

/// What a file is for, which its path says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileRole {
    /// Who and what the extension is.
    Manifest,
    /// Its WebAssembly.
    Module,
    /// The list of the files.
    List,
    /// The signature over the list.
    Signature,
    /// A template of a theme.
    Template,
    /// An asset of a theme.
    Asset,
}

/// The names that Windows keeps for devices, also before an ending.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

impl PackagePath {
    /// The most bytes a path may have.
    pub const MAX: usize = 200;
    /// The most parts a path may have.
    pub const LEVELS: usize = 8;
    /// The path of the manifest.
    pub const MANIFEST: &'static str = "extension.toml";
    /// The path of the module.
    pub const MODULE: &'static str = "module.wasm";
    /// The path of the list of files.
    pub const LIST: &'static str = "files.sha256";
    /// The path of the signature, as `ssh-keygen` names it.
    pub const SIGNATURE: &'static str = "files.sha256.sig";

    /// Checks a path.
    ///
    /// ```
    /// use domain::extension::{FileRole, PackagePath};
    ///
    /// let path = PackagePath::new("templates/post.html")?;
    /// assert_eq!(path.role(), Some(FileRole::Template));
    /// assert!(PackagePath::new("templates/../../secrets").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`], [`InvalidValue::TooDeep`], or
    /// [`InvalidValue::PackagePath`], which names the rule that is broken.
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let parts = text.split('/').count();
        if text.is_empty() {
            Err(InvalidValue::Empty)
        } else if text.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: text.len(),
            })
        } else if parts > Self::LEVELS {
            Err(InvalidValue::TooDeep { max: Self::LEVELS })
        } else {
            text.split('/')
                .try_for_each(part)
                .map(|()| Self(text.to_owned()))
        }
    }

    /// The path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What the file is for; `None` for one that has no place in a package.
    #[must_use]
    pub fn role(&self) -> Option<FileRole> {
        match self.0.as_str() {
            Self::MANIFEST => Some(FileRole::Manifest),
            Self::MODULE => Some(FileRole::Module),
            Self::LIST => Some(FileRole::List),
            Self::SIGNATURE => Some(FileRole::Signature),
            other => match other.split_once('/') {
                Some(("templates", _)) => Some(FileRole::Template),
                Some(("assets", _)) => Some(FileRole::Asset),
                _ => None,
            },
        }
    }

    /// The path in small letters, by which two that differ only in capitals are found.
    #[must_use]
    pub fn folded(&self) -> String {
        self.0.to_ascii_lowercase()
    }
}

impl fmt::Display for PackagePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Checks one part of a path.
pub(super) fn part(name: &str) -> Result<(), InvalidValue> {
    let refused = |reason| Err(InvalidValue::PackagePath { reason });
    if name.is_empty() {
        refused("must not have an empty part (`//`, or `/` at the start or end)")
    } else if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        refused("may have only the letters A to Z, digits, `.`, `-`, and `_`")
    } else if name.starts_with('.') || name.ends_with('.') {
        refused("must not have a part that begins or ends with `.`")
    } else if device(name) {
        refused("must not have a part that Windows keeps for a device, such as `con` or `nul.txt`")
    } else {
        Ok(())
    }
}

/// Whether `name` is a device of Windows, with or without an ending.
fn device(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"))
        .is_some_and(|number| matches!(number.as_bytes(), [b'0'..=b'9']));
    numbered || DEVICES.contains(&stem)
}
