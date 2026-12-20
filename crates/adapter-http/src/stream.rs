//! Sending a file in pieces, each read on a blocking thread, so that a file of any size takes the
//! memory of two pieces and never holds back other visitors.

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use hyper::body::{Body, Bytes, Frame, SizeHint};
use tokio::task::{JoinHandle, spawn_blocking};

use crate::budget::Asking;
use crate::ingress::Share;

/// The bytes of a file read at a time.
pub(crate) const PIECE: usize = 64 * 1024;

/// The same over HTTP/2, where one visitor can ask for many files at once and read none of them.
pub(crate) const HTTP_2_PIECE: usize = 16 * 1024;

/// What an answer holds: bytes that are there, or those of the file `F`.
pub(crate) enum Content<F> {
    /// What is there, until it is sent.
    Ready(Bytes),
    /// A part of a file.
    File(Pieces<F>),
}

/// The rest of a file's part.
pub(crate) struct Pieces<F> {
    /// How much of it is not yet given.
    left: u64,
    /// The bytes read at a time.
    size: usize,
    /// None: all were given, or reading failed.
    next: Option<Next<F>>,
}

/// The next piece.
enum Next<F> {
    Read(Bytes, F),
    Reading(JoinHandle<io::Result<(Bytes, F)>>),
}

impl<F: Read + Seek + Send + 'static> Pieces<F> {
    /// The `bytes` of `file`, of which the first piece is read at once. Blocks.
    pub(crate) fn read(mut file: F, bytes: &Range<u64>, size: usize) -> io::Result<Self> {
        let left = bytes.end.saturating_sub(bytes.start);
        file.seek(SeekFrom::Start(bytes.start))
            .and_then(|_| piece(file, left, size))
            .map(|(piece, file)| Self {
                left,
                size,
                next: Some(Next::Read(piece, file)),
            })
    }

    /// Gives the next piece, and starts to read the one after it.
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Option<io::Result<Bytes>>> {
        self.next
            .take()
            .map_or(Poll::Ready(None), |next| self.give(next, context).map(Some))
    }

    /// Gives `next` once it is read.
    fn give(&mut self, next: Next<F>, context: &mut Context<'_>) -> Poll<io::Result<Bytes>> {
        let read = match next {
            Next::Read(piece, file) => Ok((piece, file)),
            Next::Reading(mut reading) => match Pin::new(&mut reading).poll(context) {
                Poll::Ready(read) => read.map_err(io::Error::other).flatten(),
                Poll::Pending => {
                    self.next = Some(Next::Reading(reading));
                    return Poll::Pending;
                }
            },
        };
        Poll::Ready(read.map(|(given, file)| {
            self.left = self.left.saturating_sub(given.len() as u64);
            let (left, size) = (self.left, self.size);
            if left > 0 {
                self.next = Some(Next::Reading(spawn_blocking(move || {
                    piece(file, left, size)
                })));
            }
            given
        }))
    }
}

/// Reads the next piece of `file`, of at most `size` of the `left` bytes that are wanted, and gives the
/// file back. A file with fewer bytes is an error.
fn piece<F: Read>(mut file: F, left: u64, size: usize) -> io::Result<(Bytes, F)> {
    let mut bytes = vec![0; usize::try_from(left).map_or(size, |left| left.min(size))];
    file.read_exact(&mut bytes)
        .map(|()| (Bytes::from(bytes), file))
}

impl<F> Content<F> {
    /// The bytes that are not yet given.
    const fn left(&self) -> u64 {
        match self {
            Self::Ready(bytes) => bytes.len() as u64,
            Self::File(pieces) => pieces.left,
        }
    }
}

/// The body of an answer, and what its visitor holds until it is sent.
pub(crate) struct AnswerBody<F> {
    content: Content<F>,
    /// Given back when the answer is sent, or given up.
    _share: Option<Share>,
    /// The request, of a connection that counts them.
    asking: Option<Asking>,
}

impl<F> AnswerBody<F> {
    /// The body with `content`, which holds `share` until it is sent, in answer to `asking`.
    pub(crate) fn new(
        content: Content<F>,
        share: Option<Share>,
        mut asking: Option<Asking>,
    ) -> Self {
        if let Some(asking) = &mut asking {
            asking.sending();
            // `hyper` never asks for nothing.
            asking.progress(content.left() == 0);
        }
        Self {
            content,
            _share: share,
            asking,
        }
    }
}

/// Nothing in it is ever pinned: a file is moved to the thread that reads it.
impl<F> Unpin for AnswerBody<F> {}

/// Reports a file that could not be read to its end because of `error`.
fn file_cut_short(error: &io::Error) {
    let error = error.to_string();
    tracing::error!(error, "a file could not be read to its end");
}

impl<F: Read + Seek + Send + 'static> Body for AnswerBody<F> {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        let piece = match &mut this.content {
            Content::Ready(bytes) => Some(std::mem::take(bytes))
                .filter(|bytes| !bytes.is_empty())
                .map(Ok),
            Content::File(pieces) => ready!(pieces.poll(context)),
        };
        if let Some(Err(error)) = &piece {
            file_cut_short(error);
        }
        if let Some(asking) = &mut this.asking {
            asking.progress(this.content.left() == 0);
        }
        Poll::Ready(piece.map(|piece| piece.map(Frame::data)))
    }

    fn is_end_stream(&self) -> bool {
        self.content.left() == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.content.left())
    }
}
