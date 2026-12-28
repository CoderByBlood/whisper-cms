//! Sending a file in pieces, each read on a blocking thread, so that a file of any size takes the
//! memory of two pieces and never holds back other visitors.

use std::io::{self, Read};
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, ready};
use std::time::Instant;

use application::extensions::{Applied, RequestPhases as _, SentFacts};
use hyper::body::{Body, Bytes, Frame, SizeHint};
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, spawn_blocking};

use crate::budget::Asking;
use crate::ingress::Share;
use crate::instance::{Instances, Left};
use crate::respond::{FileOf, StateOf};

/// How many bytes of a file are read at a time: each piece is twice as large as the one before, up to
/// the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sizes {
    first: usize,
    most: usize,
}

/// The most bytes given at a time.
const PIECE: usize = 64 * 1024;

impl Sizes {
    /// Over HTTP/1.1, where a connection carries one answer.
    pub(crate) const HTTP_1: Self = Self {
        first: PIECE,
        most: PIECE,
    };

    /// Over HTTP/2, where one visitor can ask for many files at once and read none of them: more is
    /// read only for those who read. Twice the most for each of the 200 answers that a visitor may
    /// have (`Limits::visitor_unfinished`) is as much as over 100 connections of HTTP/1.1.
    pub(crate) const HTTP_2: Self = Self {
        first: 16 * 1024,
        most: 32 * 1024,
    };

    /// For the files of the sitemap, which are small: larger pieces would only take more memory of each thread
    /// that reads one.
    pub(crate) const SITEMAP: Self = Self {
        first: 16 * 1024,
        most: 16 * 1024,
    };

    /// Those from the next piece on.
    fn next(self) -> Self {
        let first = self.most.min(self.first * 2);
        Self { first, ..self }
    }
}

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
    /// The bytes read at a time, from the next piece on.
    sizes: Sizes,
    /// None: all were given, or reading failed.
    next: Option<Next<F>>,
}

/// The next piece.
enum Next<F> {
    Read(Bytes, F),
    Reading(JoinHandle<io::Result<(Bytes, F)>>),
}

impl<F: Read + Send + 'static> Pieces<F> {
    /// The next `left` bytes of `file`, of which the first piece is read at once. Blocks.
    pub(crate) fn read(file: F, left: u64, sizes: Sizes) -> io::Result<Self> {
        piece(file, left, sizes.first).map(|(piece, file)| Self {
            left,
            sizes: sizes.next(),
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
            let (left, size) = (self.left, self.sizes.first);
            if left > 0 {
                self.sizes = self.sizes.next();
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
pub(crate) struct AnswerBody<I: Instances> {
    content: Content<FileOf<I>>,
    /// Given back when the answer is sent, or given up.
    _share: Option<Share>,
    /// The request, of a connection that counts them.
    asking: Option<Asking>,
    /// What runs when the body is sent or given up.
    finish: Option<Finish<I>>,
    /// The bytes given to the connection.
    written: u64,
    /// Whether a file could not be read to its end.
    cut_short: bool,
}

/// The phase of a request after its answer was sent, and what it needs.
pub(crate) struct Finish<I: Instances> {
    /// The phases of the instance that it was answered from. Whoever sends an answer slowly does not keep them.
    pub(crate) phases: Weak<I::Phases>,
    /// Says that the instance has a request that is not finalized.
    pub(crate) left: Arc<Left>,
    /// The request, after `apply`.
    pub(crate) applied: Applied<StateOf<I>>,
    /// The status of the answer.
    pub(crate) status: u16,
    /// When the request was admitted.
    pub(crate) started: Instant,
    /// The runtime that runs the phase.
    pub(crate) runtime: Handle,
    /// Held until the phase has run, so that a server that stops waits for it.
    pub(crate) unfinished: Option<OwnedSemaphorePermit>,
    /// The places of requests that are being finalized, one of which the phase waits for.
    pub(crate) places: Arc<Semaphore>,
}

impl<I: Instances> AnswerBody<I> {
    /// The body with `content`, which holds `share` until it is sent, in answer to `asking`, and
    /// runs `finish` when it is sent or given up.
    pub(crate) fn new(
        content: Content<FileOf<I>>,
        share: Option<Share>,
        mut asking: Option<Asking>,
        finish: Option<Finish<I>>,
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
            finish,
            written: 0,
            cut_short: false,
        }
    }
}

/// When the connection is done with the body, whether it was sent to its end or not, the request is
/// finalized on a blocking thread, so that nobody waits for it but a server that stops; or at once,
/// if that takes no time. It waits for its place without a thread, as visitors need those.
impl<I: Instances> Drop for AnswerBody<I> {
    fn drop(&mut self) {
        if let Some(finish) = self.finish.take() {
            let sent = SentFacts {
                status: finish.status,
                bytes: self.written,
                complete: !self.cut_short && self.content.left() == 0,
                time: finish.started.elapsed(),
            };
            let Finish {
                phases,
                left,
                applied,
                runtime,
                unfinished,
                places,
                ..
            } = finish;
            let Some(phases) = phases.upgrade() else {
                return;
            };
            if !phases.finalizes() {
                phases.finalize(applied, sent);
                return;
            }
            drop(runtime.spawn(async move {
                let place = places.acquire_owned().await;
                drop(spawn_blocking(move || {
                    let _held = (place, unfinished);
                    phases.finalize(applied, sent);
                    // Whoever waits for this finds nobody who has them.
                    drop(phases);
                    drop(left);
                }));
            }));
        }
    }
}

/// Nothing in it is ever pinned: a file is moved to the thread that reads it.
impl<I: Instances> Unpin for AnswerBody<I> {}

/// Reports a file that could not be read to its end because of `error`.
fn file_cut_short(error: &io::Error) {
    let error = error.to_string();
    tracing::error!(error, "a file could not be read to its end");
}

impl<I: Instances> Body for AnswerBody<I> {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        let piece = match &mut this.content {
            // In pieces, so that no more of it is copied for the connection than is soon sent.
            Content::Ready(bytes) => Some(bytes.split_to(bytes.len().min(PIECE)))
                .filter(|piece| !piece.is_empty())
                .map(Ok),
            Content::File(pieces) => ready!(pieces.poll(context)),
        };
        // A body is not asked for more after its end, so only a piece is counted.
        let piece = piece.inspect(|piece| match piece {
            Ok(bytes) => this.written += bytes.len() as u64,
            Err(error) => {
                this.cut_short = true;
                file_cut_short(error);
            }
        });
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
