//! The ports of serving and the values they carry (specs/018-server-runtime
//! contracts/library-api.md).

use std::collections::BTreeSet;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use domain::address::{Address, Paged, RequestPath, Target};
use domain::content::{ContentId, ContentKind, VisibleFrom};
use domain::discovery::SitemapFile;
use domain::feed::FeedFormat;
use domain::html::RenderedContent;
use domain::media::{MediaType, ServedPath};
use domain::proposal::ErrorStatus;
use domain::redirect::Destination;
use domain::repository::{BlobId, CommitId};
use jiff::Timestamp;

use crate::discovery::{RobotsFile, StoredFile};
use crate::extensions::{Reading, RequestFacts};
use crate::index::IndexError;
use crate::markup::Excess;
use crate::menus::PreparedMenus;
use crate::proposals::BeforePage;
use crate::regions::PreparedRegions;
use crate::themes::SitePage;

/// A file of the site's media, found but not yet read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MediaFile {
    /// The id of its bytes: two files with the same id have the same bytes.
    pub blob: BlobId,
    /// How many bytes it has.
    pub size: u64,
}

/// Why a media file cannot be delivered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MediaError {
    /// The repository cannot be read.
    #[error("the site's media cannot be read: {reason}")]
    Damaged {
        /// What is wrong.
        reason: String,
    },
    /// The folder that files are delivered from cannot be written.
    #[error("the folder {} for media files cannot be written: {reason}", path.display())]
    Unwritable {
        /// The folder or file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

/// The files of `media/` and the assets of the theme at the served commit, whatever the working copy
/// holds.
pub trait SiteFiles: Send + Sync {
    /// An open file, read at its own pace by whoever opened it.
    type File: Read + Seek + Send + 'static;

    /// The file at `path`, without reading its content; `None` when nothing is there, and for a
    /// folder, a link, and a submodule.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`].
    fn find(&self, path: &ServedPath) -> Result<Option<MediaFile>, MediaError>;

    /// Opens `file`, which [`Self::find`] gave: it reads as exactly the bytes of the blob, from the
    /// first. Each call gives a file of its own, also when several are opened at the same time.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`], also for a blob the repository does not have, and
    /// [`MediaError::Unwritable`].
    fn open(&self, file: &MediaFile) -> Result<Self::File, MediaError>;
}

/// The moments at which a result stays the same: from `from` on, that instant included, and before
/// `until`.
///
/// ```
/// use application::serving::Validity;
/// use domain::content::VisibleFrom;
/// use jiff::Timestamp;
///
/// let at = |second| Timestamp::from_second(second).unwrap();
/// // A post that appears at 10, asked for at 5: its absence holds until then.
/// let validity = Validity::of(VisibleFrom::From(at(10)), at(5));
/// assert!(validity.holds(at(9)) && !validity.holds(at(10)));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Validity {
    /// The first moment; `None` when there is no earliest.
    pub from: Option<Timestamp>,
    /// The first moment after; `None` when there is no end.
    pub until: Option<Timestamp>,
}

impl Validity {
    /// The moments at which an item visible from `visible_from` is seen, or not, exactly as at
    /// `moment`.
    #[must_use]
    pub fn of(visible_from: VisibleFrom, moment: Timestamp) -> Self {
        let change = visible_from.instant();
        Self {
            from: change.filter(|change| *change <= moment),
            until: change.filter(|change| *change > moment),
        }
    }

    /// The moments that both hold.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self {
            from: self.from.max(other.from),
            until: match (self.until, other.until) {
                (Some(one), Some(another)) => Some(one.min(another)),
                (one, another) => one.or(another),
            },
        }
    }

    /// Whether the result is also that of `moment`.
    #[must_use]
    pub fn holds(&self, moment: Timestamp) -> bool {
        self.from.is_none_or(|from| from <= moment) && self.until.is_none_or(|until| moment < until)
    }
}

/// An item's rendered content, and when it may be used again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The content.
    pub content: Arc<RenderedContent>,
    /// The moments whose content it is.
    pub validity: Validity,
}

impl Kept {
    /// About how many bytes of memory the content takes.
    #[must_use]
    pub fn size(&self) -> usize {
        let outline = self.content.outline.iter();
        let entries = outline
            .map(|entry| size_of_val(entry) + entry.text.len() + entry.anchor.as_str().len());
        size_of_val(self) + self.content.html.len() + entries.sum::<usize>()
    }
}

/// Rendered content, the sizes of listings, and the site's menus, kept for reuse in memory, within a limit, for one
/// served commit.
pub trait RenderedItems: Send + Sync {
    /// The content of the item `id` at `moment`, and whether it was made now: what was kept, when its
    /// validity holds `moment`, also when an earlier call was for a later moment; otherwise what
    /// `make` gives, which is then kept when there is room. Calls for one item at the same time wait for
    /// the first of them rather than make it again.
    ///
    /// # Errors
    ///
    /// The error of `make`, which is not kept. After a `make` that panics, the next call is as if
    /// that one had not been.
    fn get_or_make<E>(
        &self,
        id: &ContentId,
        moment: Timestamp,
        make: impl FnOnce() -> Result<Kept, E>,
    ) -> Result<(Arc<RenderedContent>, bool), E>;

    /// How many items of `kind` the listing or archive `target` holds at `moment`: what was kept, when
    /// its validity holds `moment`, and otherwise what `count` gives, which is then kept.
    ///
    /// # Errors
    ///
    /// The error of `count`, which is not kept.
    fn get_or_count<E>(
        &self,
        target: &Target,
        kind: ContentKind,
        moment: Timestamp,
        count: impl FnOnce() -> Result<(u64, Validity), E>,
    ) -> Result<u64, E>;

    /// The menus and the widgets at `moment`: what was kept, when its validity holds `moment`, also when an earlier call
    /// was for a later moment; otherwise what `make` gives, which is then kept. They do not count for the
    /// limit, as a site has few. Calls at the same time wait for the first of them.
    ///
    /// # Errors
    ///
    /// The error of `make`, which is not kept. After a `make` that panics, the next call is as if
    /// that one had not been.
    fn get_or_prepare<E>(
        &self,
        moment: Timestamp,
        make: impl FnOnce() -> Result<KeptPrepared, E>,
    ) -> Result<Arc<Prepared>, E>;

    /// A store of its own that starts with the content of the items that this one keeps, but for those in `changed`:
    /// nothing else, as a change of one item can change any listing, menu, or widget. It has the same limit. Neither gets what is put into
    /// the other afterwards, so that whoever still answers from the former site cannot bring back what has changed.
    #[must_use]
    fn without(&self, changed: &BTreeSet<ContentId>) -> Self
    where
        Self: Sized;
}

/// What is on many pages and the same on all of them, but for the marks of the page that it is on. It holds
/// only what visitors see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prepared {
    /// The menus of the locations that have one.
    pub menus: PreparedMenus,
    /// The widgets of the regions that have some (specs/035-theme-regions-widgets research R6).
    pub regions: PreparedRegions,
}

/// What was prepared, kept for reuse, and when it may be used again.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptPrepared {
    /// What was prepared.
    pub prepared: Arc<Prepared>,
    /// The moments at which all of it is the same.
    pub validity: Validity,
}

/// An item that a request names (specs/022-event-bus-phases research R9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundItem {
    /// Its kind.
    pub kind: ContentKind,
    /// Its canonical address below the base address, such as `/2026/hello/`.
    pub address: String,
}

/// What is at the address that a request names, before it is answered (specs/025-theme-runtime
/// research R10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The item, when it is one, and not a listing or an archive.
    pub item: Option<FoundItem>,
    /// The format of the feed that is there, if it is one, also at an address of the theme's own.
    pub feed: Option<FeedFormat>,
    /// What is there.
    pub place: Place,
}

impl Finding {
    /// The item that is shown there, if it is one.
    #[must_use]
    pub fn shown(&self) -> Option<&ContentId> {
        match &self.place {
            Place::Shown {
                target:
                    Paged {
                        target: Target::Item(id),
                        ..
                    },
                ..
            } => Some(id),
            _ => None,
        }
    }
}

/// What is at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Something visitors see.
    Shown {
        /// What it is.
        target: Paged,
        /// Its canonical address.
        address: Address,
    },
    /// Nothing that visitors see: never why. The address may be one of the theme's own.
    Nothing {
        /// The address, below the base address.
        path: RequestPath,
    },
    /// Another address to ask at, as [`Answer::Redirect`].
    Redirect {
        /// Where to, without the request's query.
        to: Destination,
        /// Whether it is for good.
        permanent: bool,
    },
    /// Another address of the site to ask at, which the query names.
    Elsewhere {
        /// The path, with the query that it is asked with if there is one.
        location: String,
        /// Whether it is for good.
        permanent: bool,
    },
    /// A file, as [`Answer::Media`].
    Media {
        /// The file, to be opened.
        file: MediaFile,
        /// The type it is delivered as.
        media_type: MediaType,
        /// The version of it that an address may name, for an asset.
        version: Option<String>,
    },
    /// A file for crawlers, as [`Answer::Text`].
    Text(TextFile),
    /// A file of the sitemap, while the sitemap is written.
    Unwritten,
    /// It is not below the site's base address.
    Outside,
    /// It is not one a site can have.
    Malformed,
}

/// A file for crawlers (specs/038-sitemaps-discovery contracts/http.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextFile {
    /// One of the sitemap, to be opened.
    Sitemap {
        /// Which it is.
        file: SitemapFile,
        /// How long it is, and by what a crawler can tell whether it changed.
        stored: StoredFile,
    },
    /// `robots.txt`.
    Robots(RobotsFile),
}

/// How long a crawler is asked to wait while the sitemap is written.
pub const UNTIL_WRITTEN: Duration = Duration::from_secs(10);

/// What a visitor gets at an address.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// A page of the theme, or a feed: the theme's, or without a route the built-in one.
    Page(SitePage),
    /// A built-in page, as the theme shows none.
    BuiltIn(SitePage),
    /// Not the feed that was asked for, but only this status, as a plugin says.
    NoFeed {
        /// The status.
        status: ErrorStatus,
    },
    /// An address of the theme's own, whose handler failed, or a built-in page that cannot be made.
    ThemeFailed {
        /// Why, for the log and never for a visitor.
        reason: String,
    },
    /// The search page, while too many others are searching.
    SearchBusy {
        /// How long to wait before asking again.
        retry: Duration,
    },
    /// A feed, while too many others are asked for.
    FeedBusy {
        /// How long to wait before asking again.
        retry: Duration,
    },
    /// An address of the theme's own, while the theme cannot run.
    ThemeUnavailable {
        /// How long to wait before asking again.
        retry: Duration,
    },
    /// Another address to ask at, as the site says.
    Redirect {
        /// A path on this site, or the whole address of another, with the request's query when the
        /// redirect has none of its own.
        location: String,
        /// Whether it is for good.
        permanent: bool,
    },
    /// Another address of this site to ask at, as the theme or a plugin says.
    Detour {
        /// The path, with its query if it has one.
        location: String,
        /// Whether it is for good.
        permanent: bool,
        /// The route of the theme that answers so; `None` when a plugin proposed it.
        route: Option<String>,
    },
    /// A file.
    Media {
        /// The file, to be opened.
        file: MediaFile,
        /// The type it is delivered as.
        media_type: MediaType,
        /// Whether the address names this version of the file, so that it never gives another.
        lasting: bool,
    },
    /// A file for crawlers.
    Text(TextFile),
    /// A file of the sitemap, while the sitemap is written.
    Unwritten {
        /// How long to wait before asking again.
        retry: Duration,
    },
    /// Nothing that visitors see: never why.
    NotFound,
    /// The address is not one a site can have.
    Malformed,
}

/// Why there is no answer. It is never shown to a visitor.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnswerError {
    /// The index cannot be read.
    #[error(transparent)]
    Index(#[from] IndexError),
    /// A media file cannot be delivered.
    #[error(transparent)]
    Media(#[from] MediaError),
    /// An item's body is over a limit, which a checked site has none of.
    #[error("an item's body {0}")]
    Excess(Excess),
}

/// The site as it is now. A server asks once for each request, which sees that state and no other, however long it
/// takes (specs/039-live-content-updates research R7).
pub trait Current: Send + Sync + 'static {
    /// The site.
    type Answers: Answers;

    /// What requests that come now are answered from.
    fn now(&self) -> Arc<Self::Answers>;
}

/// A site that stays as it is.
impl<T: Answers> Current for Arc<T> {
    type Answers = T;

    fn now(&self) -> Self {
        Self::clone(self)
    }
}

/// What a server asks for each request.
pub trait Answers: Send + Sync + 'static {
    /// An open file: a media file, or one of the sitemap.
    type File: Read + Send + 'static;

    /// What is at `path` with `query`, as the request wrote them, at `moment`.
    ///
    /// # Errors
    ///
    /// [`AnswerError`].
    fn find(
        &self,
        path: &str,
        query: Option<&str>,
        moment: Timestamp,
    ) -> Result<Finding, AnswerError>;

    /// What visitors get who found `finding` at `moment`, which is that of [`Self::find`]. `asked`
    /// gives the request, if it is needed. What plugins proposed `before` the page, instead of it or for its
    /// menus, is ignored where there would be no page: at files, those for crawlers, redirects of the site, and addresses
    /// that a site cannot have.
    ///
    /// # Errors
    ///
    /// [`AnswerError`].
    fn answer(
        &self,
        finding: Finding,
        before: &BeforePage,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError>;

    /// What [`Self::answer`] gives when no plugin proposed anything, only to see whether it is a page: a failure of the
    /// theme does not count against it, as no visitor asked.
    ///
    /// # Errors
    ///
    /// [`AnswerError`].
    fn sample(
        &self,
        finding: Finding,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError>;

    /// The commit that all of it is of.
    fn commit(&self) -> &CommitId;

    /// What visitors see at `moment`, for the plugins of a request for a page that shows the item `shown`, if it
    /// shows one. It is asked for nothing unless a plugin asks.
    fn reading(&self, shown: Option<ContentId>, moment: Timestamp) -> impl Reading;

    /// Opens the file of an [`Answer::Media`], to be read from its byte `from` on.
    ///
    /// # Errors
    ///
    /// [`AnswerError::Media`].
    fn open(&self, file: &MediaFile, from: u64) -> Result<Self::File, AnswerError>;

    /// Opens the `file` of a [`TextFile::Sitemap`] that is `stored`; `None` when there is another sitemap by
    /// now, so that whoever asked must ask again.
    ///
    /// # Errors
    ///
    /// [`AnswerError::Index`].
    fn open_sitemap(
        &self,
        file: &SitemapFile,
        stored: &StoredFile,
    ) -> Result<Option<Self::File>, AnswerError>;
}
