//! Dated and hierarchical items, as posts and pages, and what they share.

use crate::configuration::InvalidValue;
use crate::media::{Attachments, Gallery, Medium};
use crate::policy::{IdentityId, IdentityName, ItemKind, Status};
use crate::template::TemplateName;

use super::{
    Assignments, ContentId, ContentKind, ContentPath, ContentTitle, Dates, Excerpt, Fields, Slug,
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

    /// Whether an item with this status must have a `date`: every scheduled item, and published
    /// and private items of a dated kind, as posts (`dated`).
    #[must_use]
    pub const fn needs_date(self, dated: bool) -> bool {
        matches!(
            (self, dated),
            (Self::Scheduled, _) | (Self::Published | Self::Private, true)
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

/// `Ok(())` unless an item with `details`, dated as posts or not, must have a date and has none.
const fn with_date(dated: bool, details: &Details) -> Result<(), InvalidValue> {
    if details.status.needs_date(dated) && details.dates.date().is_none() {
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
    pub featured_image: Option<Medium>,
    /// Its pictures.
    pub gallery: Gallery,
    /// What it offers for download.
    pub attachments: Attachments,
    /// The template of the theme that it is to be shown with, if the theme offers it.
    pub template: Option<TemplateName>,
    /// The terms it lists, by taxonomy, as written.
    pub terms: Assignments,
    /// Its custom fields, as written; without defaults.
    pub fields: Fields,
}

/// A dated item, listed in archives: a post, or an item of a declared type that is not
/// hierarchical (specs/013-custom-content-types research R4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Post {
    kind: ContentKind,
    path: ContentPath,
    details: Details,
    sticky: bool,
}

impl Post {
    /// A dated item of `kind` at `path` under its kind's folder. Whether a declared kind is dated
    /// is the site's to say ([`super::ContentTypes`]): its caller checks it.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::WrongShape`] when `kind` is [`ContentKind::Page`], and
    /// [`InvalidValue::StatusNeedsDate`] when it is published, scheduled, or private and has no
    /// date.
    pub fn new(
        kind: ContentKind,
        path: ContentPath,
        details: Details,
        sticky: bool,
    ) -> Result<Self, InvalidValue> {
        if kind == ContentKind::Page {
            Err(InvalidValue::WrongShape { shape: "dated" })
        } else {
            with_date(true, &details).map(|()| Self {
                kind,
                path,
                details,
                sticky,
            })
        }
    }

    /// Its kind: [`ContentKind::Post`] or a declared dated kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        self.kind
    }

    /// Its path within its kind's folder.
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

/// A standalone item, which may have a parent of its kind: a page, or an item of a declared
/// hierarchical type (specs/013-custom-content-types research R4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Page {
    kind: ContentKind,
    path: ContentPath,
    details: Details,
    parent: Option<ContentPath>,
}

impl Page {
    /// A hierarchical item of `kind` at `path` under its kind's folder, below the item of its kind
    /// at `parent`, if any. Whether the parent exists is a rule of the whole site
    /// ([`super::ContentSet`]); whether a declared kind is hierarchical is the site's to say
    /// ([`super::ContentTypes`]): its caller checks it.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::WrongShape`] when `kind` is [`ContentKind::Post`], and
    /// [`InvalidValue::StatusNeedsDate`] when it is scheduled and has no date.
    pub fn new(
        kind: ContentKind,
        path: ContentPath,
        details: Details,
        parent: Option<ContentPath>,
    ) -> Result<Self, InvalidValue> {
        if kind == ContentKind::Post {
            Err(InvalidValue::WrongShape {
                shape: "hierarchical",
            })
        } else {
            with_date(false, &details).map(|()| Self {
                kind,
                path,
                details,
                parent,
            })
        }
    }

    /// Its kind: [`ContentKind::Page`] or a declared hierarchical kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        self.kind
    }

    /// Its path within its kind's folder.
    #[must_use]
    pub const fn path(&self) -> &ContentPath {
        &self.path
    }

    /// What it shares with posts.
    #[must_use]
    pub const fn details(&self) -> &Details {
        &self.details
    }

    /// The path of its parent, an item of its kind.
    #[must_use]
    pub const fn parent(&self) -> Option<&ContentPath> {
        self.parent.as_ref()
    }
}

/// A dated item, as a post, or a hierarchical one, as a page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ContentItem {
    /// A dated item: a post, or an item of a dated declared type.
    Post(Post),
    /// A hierarchical item: a page, or an item of a hierarchical declared type.
    Page(Page),
}

impl ContentItem {
    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> ContentKind {
        match self {
            Self::Post(post) => post.kind,
            Self::Page(page) => page.kind,
        }
    }

    /// Its kind for policy questions: a dated item is a post and a hierarchical one a page
    /// (specs/013-custom-content-types research R12).
    #[must_use]
    pub const fn item_kind(&self) -> ItemKind {
        match self {
            Self::Post(_) => ItemKind::Post,
            Self::Page(_) => ItemKind::Page,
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

    /// The same item with the custom fields `fields`. Nothing else changes; the fields are
    /// checked against the item's type by [`super::ContentType::check_fields`].
    #[must_use]
    pub fn with_fields(self, fields: Fields) -> Self {
        match self {
            Self::Post(post) => Self::Post(Post {
                details: Details {
                    fields,
                    ..post.details
                },
                ..post
            }),
            Self::Page(page) => Self::Page(Page {
                details: Details {
                    fields,
                    ..page.details
                },
                ..page
            }),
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
