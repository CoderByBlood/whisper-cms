//! What the host found at an address, as far as it chooses a route (research R1, R2).

use std::fmt;

use crate::address::Target;
use crate::content::{ContentKind, TaxonomySlug, TypeSlug};

/// What kind of page an address has. The host decides it, and a theme binds handlers to it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PageKind {
    /// The listing of posts, any page of it.
    Home,
    /// A post.
    Post,
    /// A page.
    Page,
    /// An item of a declared type.
    Item(TypeSlug),
    /// The listing of a declared type.
    Listing(TypeSlug),
    /// The archive of a term of a taxonomy, `categories` and `tags` included.
    Archive(TaxonomySlug),
    /// The archive of an author.
    AuthorArchive,
    /// The archive of a year, a month, or a day.
    DateArchive,
    /// Nothing that visitors see.
    NotFound,
}

impl PageKind {
    /// The kind of the page that shows `target`, or that says that nothing is there.
    ///
    /// ```
    /// use domain::address::Target;
    /// use domain::content::ContentKind;
    /// use domain::theme::PageKind;
    ///
    /// assert_eq!(PageKind::of(Some(&Target::Listing(ContentKind::Post))), PageKind::Home);
    /// assert_eq!(PageKind::of(None), PageKind::NotFound);
    /// ```
    #[must_use]
    pub fn of(target: Option<&Target>) -> Self {
        match target {
            None => Self::NotFound,
            Some(Target::Item(id)) => match id.kind() {
                ContentKind::Post => Self::Post,
                ContentKind::Page => Self::Page,
                ContentKind::Custom(slug) => Self::Item(slug),
            },
            Some(Target::Listing(ContentKind::Custom(slug))) => Self::Listing(*slug),
            // Pages have no listing: theirs would be shown as that of posts is.
            Some(Target::Listing(ContentKind::Post | ContentKind::Page)) => Self::Home,
            Some(Target::Term(term)) => Self::Archive(term.taxonomy().clone()),
            Some(Target::Author { .. }) => Self::AuthorArchive,
            Some(Target::Date { .. }) => Self::DateArchive,
        }
    }

    /// Whether it shows one item.
    #[must_use]
    pub const fn is_item(&self) -> bool {
        matches!(self, Self::Post | Self::Page | Self::Item(_))
    }

    /// The status that its page has unless the theme says otherwise: 404 for
    /// [`Self::NotFound`], and else 200.
    #[must_use]
    pub const fn status(&self) -> u16 {
        match self {
            Self::NotFound => 404,
            _ => 200,
        }
    }
}

impl fmt::Display for PageKind {
    /// As a manifest writes it, such as `post` or `archive:categories`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Home => f.write_str("home"),
            Self::Post => f.write_str("post"),
            Self::Page => f.write_str("page"),
            Self::Item(slug) => write!(f, "item:{slug}"),
            Self::Listing(slug) => write!(f, "listing:{slug}"),
            Self::Archive(slug) => write!(f, "archive:{slug}"),
            Self::AuthorArchive => f.write_str("author-archive"),
            Self::DateArchive => f.write_str("date-archive"),
            Self::NotFound => f.write_str("not-found"),
        }
    }
}
