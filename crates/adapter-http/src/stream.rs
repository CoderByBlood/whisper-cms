//! Sending a file in pieces, each read on a blocking thread, so that a file of any size takes the
//! memory of two pieces and never holds back other visitors.

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use hyper::body::{Body, Bytes, Frame, SizeHint};
use tokio::task::{JoinHandle, spawn_blocking};

/// The bytes read at a time.
const PIECE: usize = 64 * 1024;

/// The body of an answer: bytes that are there, or those of the file `F`.
pub(crate) enum AnswerBody<F> {
    /// What is there, until it is sent.
    Ready(Bytes),
    /// A part of a file.
    File(Pieces<F>),
}

/// The rest of a file's part.
pub(crate) struct Pieces<F> {
    /// How much of it is not yet given.
    left: u64,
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
    pub(crate) fn read(mut file: F, bytes: &Range<u64>) -> io::Result<Self> {
        let left = bytes.end.saturating_sub(bytes.start);
        file.seek(SeekFrom::Start(bytes.start))
            .and_then(|_| piece(file, left))
            .map(|(piece, file)| Self {
                left,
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
            let left = self.left;
            if left > 0 {
                self.next = Some(Next::Reading(spawn_blocking(move || piece(file, left))));
            }
            given
        }))
    }
}

/// Reads the next piece of `file`, of which `left` bytes are wanted, and gives the file back. A file
/// with fewer bytes is an error.
fn piece<F: Read>(mut file: F, left: u64) -> io::Result<(Bytes, F)> {
    let mut bytes = vec![0; usize::try_from(left).map_or(PIECE, |left| left.min(PIECE))];
    file.read_exact(&mut bytes)
        .map(|()| (Bytes::from(bytes), file))
}

/// Nothing in it is ever pinned: a file is moved to the thread that reads it.
impl<F> Unpin for AnswerBody<F> {}

impl<F: Read + Seek + Send + 'static> Body for AnswerBody<F> {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let piece = match self.get_mut() {
            Self::Ready(bytes) => Some(std::mem::take(bytes))
                .filter(|bytes| !bytes.is_empty())
                .map(Ok),
            Self::File(pieces) => ready!(pieces.poll(context)),
        };
        Poll::Ready(piece.map(|piece| piece.map(Frame::data)))
    }

    fn is_end_stream(&self) -> bool {
        self.size_hint().exact() == Some(0)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(match self {
            Self::Ready(bytes) => bytes.len() as u64,
            Self::File(pieces) => pieces.left,
        })
    }
}
