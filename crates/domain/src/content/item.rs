//! Posts, pages, and what they share.

use crate::configuration::InvalidValue;
use crate::policy::{IdentityId, IdentityName, Status};

use super::{
    Assignments, ContentId, ContentKind, ContentPath, ContentTitle, Dates, Excerpt, FeaturedImage,
    Slug,
};

/// Whether an item is public, and from when (specs/011-publishing-states data-model.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentStatus {
    /// Not public; the default.
    #[default]
    Draft,
    /// Public from its date; a page without a date is always public.
    Published,
    /// Public from its date, which it must have.
    Scheduled,
    /// Never public: only signed-in admins see it.
    Private,
}

impl ContentStatus {
    /// Every status, in the order of its name in messages.
    pub const ALL: [Self; 4] = [Self::Draft, Self::Published, Self::Scheduled, Self::Private];

    /// Reads a status.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Status`] for anything but the four names.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or(InvalidValue::Status)
    }

    /// The status's name: `draft`, `published`, `scheduled`, or `private`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
            Self::Scheduled => "scheduled",
            Self::Private => "private",
        }
    }

    /// Whether an item of `kind` with this status must have a `date`: every scheduled item, and
    /// published and private posts.
    #[must_use]
    pub const fn needs_date(self, kind: ContentKind) -> bool {
        matches!(
            (self, kind),
            (Self::Scheduled, _) | (Self::Published | Self::Private, ContentKind::Post)
        )
    }
}

impl From<ContentStatus> for Status {
    fn from(status: ContentStatus) -> Self {
        match status {
            ContentStatus::Draft => Self::Draft,
            ContentStatus::Published => Self::Published,
            ContentStatus::Scheduled => Self::Scheduled,
            ContentStatus::Private => Self::Private,
        }
    }
}

/// `Ok(())` unless an item of `kind` with `details` must have a date and has none.
const fn dated(kind: ContentKind, details: &Details) -> Result<(), InvalidValue> {
    if details.status.needs_date(kind) && details.dates.date().is_none() {
        Err(InvalidValue::StatusNeedsDate {
            status: details.status.as_str(),
        })
    } else {
        Ok(())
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
    /// The terms it lists, by taxonomy, as written.
    pub terms: Assignments,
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
    /// [`InvalidValue::StatusNeedsDate`] when it is published, scheduled, or private and has no
    /// date.
    pub fn new(path: ContentPath, details: Details, sticky: bool) -> Result<Self, InvalidValue> {
        dated(ContentKind::Post, &details).map(|()| Self {
            path,
            details,
            sticky,
        })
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
    ///
    /// # Errors
    ///
    /// [`InvalidValue::StatusNeedsDate`] when it is scheduled and has no date.
    pub fn new(
        path: ContentPath,
        details: Details,
        parent: Option<ContentPath>,
    ) -> Result<Self, InvalidValue> {
        dated(ContentKind::Page, &details).map(|()| Self {
            path,
            details,
            parent,
        })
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

    /// The same item listing `terms`. Nothing else changes, and no rule of an item depends on its
    /// terms, so it needs no check.
    #[must_use]
    pub fn with_terms(self, terms: Assignments) -> Self {
        match self {
            Self::Post(post) => Self::Post(Post {
                details: Details {
                    terms,
                    ..post.details
                },
                ..post
            }),
            Self::Page(page) => Self::Page(Page {
                details: Details {
                    terms,
                    ..page.details
                },
                ..page
            }),
        }
    }

    /// The identity it belongs to, for policy questions: its author.
    #[must_use]
    pub fn owner(&self) -> IdentityId {
        IdentityId::Admin(self.details().author.clone())
    }
}
