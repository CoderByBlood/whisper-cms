//! The ports of serving and the values they carry (specs/018-server-runtime
//! contracts/library-api.md).

use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;

use domain::content::{ContentId, ContentKind, VisibleFrom};
use domain::html::RenderedContent;
use domain::media::{MediaPath, MediaType};
use domain::repository::BlobId;
use jiff::Timestamp;

use crate::index::IndexError;
use crate::markup::Excess;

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

/// The files of `media/` at the served commit, whatever the working copy holds.
pub trait MediaFiles: Send + Sync {
    /// An open file, read at its own pace by whoever opened it.
    type File: Read + Seek + Send + 'static;

    /// The file at `path`, without reading its content; `None` when nothing is there, and for a
    /// folder, a link, and a submodule.
    ///
    /// # Errors
    ///
    /// [`MediaError::Damaged`].
    fn find(&self, path: &MediaPath) -> Result<Option<MediaFile>, MediaError>;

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

/// Rendered content kept for reuse in memory, within a limit, for one served commit.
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
}

/// An item that a request names (specs/022-event-bus-phases research R9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundItem {
    /// Its kind.
    pub kind: ContentKind,
    /// Its canonical address below the base address, such as `/2026/hello/`.
    pub address: String,
}

/// What a visitor gets at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Something visitors see, which no theme can show yet.
    NoTheme {
        /// The item, when it is one and not a listing or an archive.
        item: Option<FoundItem>,
    },
    /// Another address to ask at.
    Redirect {
        /// A path on this site, or the whole address of another, with the request's query when the
        /// redirect has none of its own.
        location: String,
        /// Whether it is for good.
        permanent: bool,
    },
    /// A file.
    Media {
        /// The file, to be opened.
        file: MediaFile,
        /// The type it is delivered as.
        media_type: MediaType,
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

/// What a server asks for each request.
pub trait Answers: Send + Sync + 'static {
    /// An open media file.
    type File: Read + Seek + Send + 'static;

    /// What visitors get at `path`, as the request wrote it, at `moment`; `query` is what followed its
    /// `?`.
    ///
    /// # Errors
    ///
    /// [`AnswerError`].
    fn answer(
        &self,
        path: &str,
        query: Option<&str>,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError>;

    /// Opens the file of an [`Answer::Media`].
    ///
    /// # Errors
    ///
    /// [`AnswerError::Media`].
    fn open(&self, file: &MediaFile) -> Result<Self::File, AnswerError>;
}
