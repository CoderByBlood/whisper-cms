//! The page that a site has at its home address, and the one at whose address its latest posts are
//! (specs/032-default-theme research R1, R2).

use super::Address;
use crate::content::{ContentId, ContentKind, ContentPath};

/// The pages that `[front_page]` in `site.toml` names. Whether they are used depends on what visitors
/// see at a moment: see [`InForce`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FrontPage {
    page: ContentPath,
    posts: Option<ContentPath>,
}

impl FrontPage {
    /// The page at `page` as the front page, and, if it is given, the one at `posts` as the posts page;
    /// `None` when both are the same.
    ///
    /// ```
    /// # use domain::address::FrontPage;
    /// # use domain::content::ContentPath;
    /// let (welcome, news) = (ContentPath::new("welcome")?, ContentPath::new("news")?);
    /// let front = FrontPage::new(welcome.clone(), Some(news)).ok_or("two pages")?;
    /// assert_eq!(front.page().to_string(), "content/pages/welcome.md");
    /// assert_eq!(FrontPage::new(welcome.clone(), Some(welcome)), None);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn new(page: ContentPath, posts: Option<ContentPath>) -> Option<Self> {
        (posts.as_ref() != Some(&page)).then_some(Self { page, posts })
    }

    /// Whether `id` is the front page.
    #[must_use]
    pub fn is(&self, id: &ContentId) -> bool {
        id.kind() == ContentKind::Page && *id.path() == self.page
    }

    /// Whether `id` is the posts page.
    #[must_use]
    pub fn is_posts(&self, id: &ContentId) -> bool {
        id.kind() == ContentKind::Page && self.posts.as_ref() == Some(id.path())
    }

    /// The front page.
    #[must_use]
    pub fn page(&self) -> ContentId {
        ContentId::new(ContentKind::Page, self.page.clone())
    }

    /// The posts page, if one is named.
    #[must_use]
    pub fn posts(&self) -> Option<ContentId> {
        let posts = self.posts.clone();
        posts.map(|path| ContentId::new(ContentKind::Page, path))
    }
}

/// The front page that visitors see at one moment: the home address is its address, and the listing of the
/// posts is elsewhere, or nowhere.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InForce {
    /// The page at the home address.
    pub page: ContentId,
    /// The address of the listing of the posts, which is that of the posts page; `None` when none is
    /// named or visitors do not see it.
    pub posts: Option<Address>,
}
