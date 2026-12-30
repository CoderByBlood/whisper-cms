//! What a connection of HTTP/2 may do (specs/019-ingress-controller research R15): `h2` limits what
//! it sees itself, and this limits the rest. A browser never reaches any of it.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::time::sleep;

use crate::server::Limits;

/// The bytes that a visitor may send for each request: its head, and what keeps the connection going.
const FOR_A_REQUEST: u64 = 32 * 1024;

/// The bytes sent for which a visitor may send one: they say how much they have read.
const SENT_FOR_ONE: u64 = 64;

/// Why a connection is ended while nothing is wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quiet {
    /// Nothing was asked for a while.
    Idle,
    /// Nothing of any answer was read for a while.
    Unread,
}

/// What one connection did.
#[derive(Debug)]
struct Done {
    /// Whether it speaks HTTP/2, which is when the limits begin to hold.
    http2: bool,
    read: u64,
    sent: u64,
    requests: u64,
    /// The bytes of the messages that the server began to read, and may still come.
    messages: u64,
    /// The requests that are not finished.
    open: usize,
    /// Those of them whose answer is being sent.
    sending: usize,
    cancelled: usize,
    finished: usize,
    /// When a request last began, ended, or had some of its answer sent.
    progress: Instant,
    /// Whether the visitor, or the network, ended the connection.
    ended: bool,
    /// Whether it was closed for what it did.
    abusive: bool,
}

/// What a connection did, and may do.
#[derive(Debug)]
pub(crate) struct Budget {
    cancelled: usize,
    idle_bytes: u64,
    idle: Duration,
    unread: Duration,
    /// Interior mutability: the connection and its requests run on any thread.
    done: Mutex<Done>,
}

impl Budget {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            cancelled: limits.cancelled,
            idle_bytes: limits.idle_bytes,
            idle: limits.head_time,
            unread: limits.unread,
            done: Mutex::new(Done {
                http2: false,
                read: 0,
                sent: 0,
                requests: 0,
                messages: 0,
                open: 0,
                sending: 0,
                cancelled: 0,
                finished: 0,
                progress: Instant::now(),
                ended: false,
                abusive: false,
            }),
        }
    }

    fn done(&self) -> MutexGuard<'_, Done> {
        self.done.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The connection speaks HTTP/2 from now on.
    pub(crate) fn begin(&self) {
        let mut done = self.done();
        done.http2 = true;
        done.progress = Instant::now();
    }

    /// The visitor has sent `bytes`; none when they have ended the connection.
    ///
    /// # Errors
    ///
    /// When the connection has done what no browser does.
    pub(crate) fn read(&self, bytes: usize) -> io::Result<()> {
        let mut done = self.done();
        done.ended |= bytes == 0;
        done.read = done.read.saturating_add(bytes as u64);
        let purposes = done.requests.saturating_mul(FOR_A_REQUEST);
        let allowed = self
            .idle_bytes
            .saturating_add(purposes)
            .saturating_add(done.messages)
            .saturating_add(done.sent / SENT_FOR_ONE);
        let cancels = done.cancelled > self.cancelled && done.cancelled > done.finished;
        if done.http2 && (done.read > allowed || cancels) {
            done.abusive = true;
            Err(io::ErrorKind::ConnectionAborted.into())
        } else {
            Ok(())
        }
    }

    /// The visitor was sent `bytes`.
    pub(crate) fn sent(&self, bytes: usize) {
        let mut done = self.done();
        done.sent = done.sent.saturating_add(bytes as u64);
    }

    /// The network ended the connection.
    pub(crate) fn failed(&self) {
        self.done().ended = true;
    }

    /// Whether a connection that ended with an error did what no browser does: here, or in the view of
    /// `h2`, which is when neither the visitor nor the network ended it.
    pub(crate) fn abusive(&self) -> bool {
        let done = self.done();
        done.abusive || !done.ended
    }

    /// Begins a request.
    pub(crate) fn request(this: &Arc<Self>) -> Asking {
        let mut done = this.done();
        done.requests = done.requests.saturating_add(1);
        done.open = done.open.saturating_add(1);
        done.progress = Instant::now();
        Asking {
            budget: Arc::clone(this),
            sending: false,
            finished: false,
        }
    }

    /// Waits until the connection has been quiet for too long.
    pub(crate) async fn quiet(&self) -> Quiet {
        loop {
            let wait = match self.left() {
                Ok(left) => left,
                Err(quiet) => return quiet,
            };
            sleep(wait).await;
        }
    }

    /// The least time until the connection can have been quiet for too long, or how it has been.
    fn left(&self) -> Result<Duration, Quiet> {
        let done = self.done();
        let (allowed, quiet) = match (done.open, done.sending) {
            (0, _) => (self.idle, Quiet::Idle),
            // The server is still looking something up.
            (_, 0) => return Ok(self.idle),
            _ => (self.unread, Quiet::Unread),
        };
        let left = allowed.saturating_sub(done.progress.elapsed());
        drop(done);
        if left.is_zero() { Err(quiet) } else { Ok(left) }
    }
}

/// A request that is not finished. Dropped before it is, it was cancelled.
#[derive(Debug)]
pub(crate) struct Asking {
    budget: Arc<Budget>,
    sending: bool,
    finished: bool,
}

impl Asking {
    /// Its message is read from now on, of at most `limit` bytes. A quarter more is for what is around
    /// its pieces.
    pub(crate) fn reads(&self, limit: usize) {
        let bytes = limit.saturating_add(limit / 4);
        let mut done = self.budget.done();
        done.messages = done.messages.saturating_add(bytes as u64);
    }

    /// Its answer is being sent from now on.
    pub(crate) fn sending(&mut self) {
        self.sending = true;
        let mut done = self.budget.done();
        done.sending = done.sending.saturating_add(1);
        done.progress = Instant::now();
    }

    /// Some of its answer is given to the connection, the last of it when it is `finished`. It counts as finished from
    /// then on, and not only when it is dropped: that is on another thread, maybe after the visitor has the answer and
    /// has cancelled others.
    pub(crate) fn progress(&mut self, finished: bool) {
        let mut done = self.budget.done();
        done.progress = Instant::now();
        if finished && !self.finished {
            self.finished = true;
            done.finished = done.finished.saturating_add(1);
        }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        let mut done = self.budget.done();
        done.open = done.open.saturating_sub(1);
        done.sending = done.sending.saturating_sub(usize::from(self.sending));
        done.progress = Instant::now();
        done.cancelled = { done.cancelled }.saturating_add(usize::from(!self.finished));
    }
}
