//! Posts, pages, and what they share.

use crate::configuration::InvalidValue;
use crate::policy::{IdentityId, IdentityName, Status};

use super::{
    ContentId, ContentKind, ContentPath, ContentTitle, Dates, Excerpt, FeaturedImage, Slug,
};

/// Whether an item is public. Feature 11 adds scheduled and private items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentStatus {
    /// Not public; the default.
    #[default]
    Draft,
    /// Public.
    Published,
}

impl ContentStatus {
    /// Reads a status.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Status`], saying whether it is a status a later release supports.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        match text {
            "draft" => Ok(Self::Draft),
            "published" => Ok(Self::Published),
            "scheduled" | "private" => Err(InvalidValue::Status { later: true }),
            _ => Err(InvalidValue::Status { later: false }),
        }
    }

    /// The status's name: `draft` or `published`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
        }
    }
}

impl From<ContentStatus> for Status {
    fn from(status: ContentStatus) -> Self {
        match status {
            ContentStatus::Draft => Self::Draft,
            ContentStatus::Published => Self::Published,
        }
    }
}

/// What every item has. Each field holds only valid values; the rules between fields are kept by
/// [`Post::new`] and [`Dates::new`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Details {
    /// The title.
    pub title: ContentTitle,
    /// The slug: given, or taken from the file name.
    pub slug: Slug,
    /// Whether it is public.
    pub status: ContentStatus,
    /// The admin it belongs to.
    pub author: IdentityName,
    /// When it was published and updated.
    pub dates: Dates,
    /// A short summary.
    pub excerpt: Option<Excerpt>,
    /// Its featured image.
    pub featured_image: Option<FeaturedImage>,
}

/// A dated item, listed in archives.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Post {
    path: ContentPath,
    details: Details,
    sticky: bool,
}

impl Post {
    /// A post at `path` under `content/posts/`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::PublishedWithoutDate`] when it is published and has no date.
    pub fn new(path: ContentPath, details: Details, sticky: bool) -> Result<Self, InvalidValue> {
        if details.status == ContentStatus::Published && details.dates.date().is_none() {
            Err(InvalidValue::PublishedWithoutDate)
        } else {
            Ok(Self {
                path,
                details,
                sticky,
            })
        }
    }

    /// Its path within `content/posts/`.
    #[must_use]
    pub const fn path(&self) -> &ContentPath {
        &self.path
    }

    /// What it shares with pages.
    #[must_use]
    pub const fn details(&self) -> &Details {
        &self.details
    }

    /// Whether it is kept at the top of lists.
    #[must_use]
    pub const fn sticky(&self) -> bool {
        self.sticky
    }
}

/// A standalone item, which may have a parent page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Page {
    path: ContentPath,
    details: Details,
    parent: Option<ContentPath>,
}

impl Page {
    /// A page at `path` under `content/pages/`, below the page at `parent`, if any. Whether the
    /// parent exists is a rule of the whole site ([`super::ContentSet`]).
    #[must_use]
    pub const fn new(path: ContentPath, details: Details, parent: Option<ContentPath>) -> Self {
        Self {
            path,
            details,
            parent,
        }
    }

    /// Its path within `content/pages/`.
    #[must_use]
    pub const fn path(&self) -> &ContentPath {
        &self.path
    }

    /// What it shares with posts.
    #[must_use]
    pub const fn details(&self) -> &Details {
        &self.details
    }

    /// The path of its parent page.
    #[must_use]
    pub const fn parent(&self) -> Option<&ContentPath> {
        self.parent.as_ref()
    }
}

/// A post or a page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContentItem {
    /// A post.
    Post(Post),
    /// A page.
    Page(Page),
}

impl ContentItem {
    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        match self {
            Self::Post(_) => ContentKind::Post,
            Self::Page(_) => ContentKind::Page,
        }
    }

    /// Its path within its kind's folder.
    #[must_use]
    pub const fn path(&self) -> &ContentPath {
        match self {
            Self::Post(post) => post.path(),
            Self::Page(page) => page.path(),
        }
    }

    /// Its identity.
    #[must_use]
    pub fn id(&self) -> ContentId {
        ContentId::new(self.kind(), self.path().clone())
    }

    /// What every item has.
    #[must_use]
    pub const fn details(&self) -> &Details {
        match self {
            Self::Post(post) => post.details(),
            Self::Page(page) => page.details(),
        }
    }

    /// The identity it belongs to, for policy questions: its author.
    #[must_use]
    pub fn owner(&self) -> IdentityId {
        IdentityId::Admin(self.details().author.clone())
    }
}
