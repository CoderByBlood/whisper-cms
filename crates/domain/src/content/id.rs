//! What an item is and where its file is.

use std::fmt;

use unicode_normalization::UnicodeNormalization;

use super::TypeSlug;
use crate::configuration::InvalidValue;
use crate::repository::RepositoryPath;

/// A kind of content, each in its own folder under `content/`: posts, pages, or a type the site
/// declares (specs/013-custom-content-types research R2). Ordered posts, pages, then declared
/// kinds by slug.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentKind {
    /// Dated items, listed in archives, under `content/posts/`.
    Post,
    /// Standalone items that may have a parent page, under `content/pages/`.
    Page,
    /// The items of a declared type, under `content/<slug>/`.
    Custom(TypeSlug),
}

impl ContentKind {
    /// The kind's folder under `content/`: `posts`, `pages`, or the type's slug.
    #[must_use]
    pub fn folder(&self) -> &str {
        match self {
            Self::Post => "posts",
            Self::Page => "pages",
            Self::Custom(slug) => slug.as_str(),
        }
    }

    /// The kind's name in messages: `post`, `page`, or the type's slug.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Post => "post",
            Self::Page => "page",
            Self::Custom(slug) => slug.as_str(),
        }
    }
}

/// An item's path within its kind's folder, without `.md`, such as `about/team`: a valid
/// repository path, kept in Unicode composed form (NFC), so the same name stored two ways by two
/// file systems is one path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentPath(String);

impl ContentPath {
    /// Checks a path and puts it in composed form.
    ///
    /// ```
    /// # use domain::content::ContentPath;
    /// assert_eq!(ContentPath::new("cafe\u{301}").map(|p| p.as_str().to_owned()), Ok("caf\u{e9}".to_owned()));
    /// assert!(ContentPath::new("../x").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`RepositoryPath::new`].
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        let composed: String = value.nfc().collect();
        RepositoryPath::new(composed).map(|path| Self(path.as_str().to_owned()))
    }

    /// The path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The last component: the file name without `.md`.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }

    /// The path as a case-insensitive file system sees it: lowercase, in composed form.
    pub(crate) fn folded(&self) -> String {
        self.0.chars().flat_map(char::to_lowercase).nfc().collect()
    }
}

impl fmt::Display for ContentPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An item's identity: its kind and its path. Changing a title or slug never changes it.
/// Ordered by kind, then by path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentId {
    kind: ContentKind,
    path: ContentPath,
}

impl ContentId {
    /// The identity of the item of `kind` at `path`.
    #[must_use]
    pub const fn new(kind: ContentKind, path: ContentPath) -> Self {
        Self { kind, path }
    }

    /// The kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        self.kind
    }

    /// The path within the kind's folder.
    #[must_use]
    pub const fn path(&self) -> &ContentPath {
        &self.path
    }
}

impl fmt::Display for ContentId {
    /// The file's path in the repository, such as `content/pages/about/team.md`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "content/{}/{}.md", self.kind.folder(), self.path)
    }
}
