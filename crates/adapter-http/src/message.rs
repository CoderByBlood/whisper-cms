//! The messages that callers of endpoints send: read in pieces, within their limits, before anything
//! runs for them (specs/027-plugin-endpoints research R5).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use domain::ingress::VisitorAddress;
use hyper::body::{Body, Bytes, Frame};
use std::future::poll_fn;
use std::pin::Pin;
use tokio::time::timeout;

/// Why a message is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotTaken {
    /// It is larger than its endpoint takes.
    TooLarge,
    /// It did not arrive in time.
    TooSlow,
    /// There is no room for more of it.
    NoRoom,
    /// The caller left before its end.
    Left,
}

/// The memory that messages take.
#[derive(Debug, Default)]
struct Held {
    all: usize,
    /// That of each caller who has any.
    callers: HashMap<VisitorAddress, usize>,
}

/// The room for messages, of one caller and of all. What is counted is what has arrived, and not what
/// was announced, so that callers who send nothing take nothing.
#[derive(Debug)]
pub(crate) struct Messages {
    all: usize,
    each: usize,
    /// Interior mutability: messages arrive on every thread.
    held: Mutex<Held>,
}

impl Messages {
    /// Room for `all` bytes together, of which one caller may take `each`.
    pub(crate) fn new(all: usize, each: usize) -> Self {
        Self {
            all,
            each,
            held: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The bytes of all messages that are there now.
    pub(crate) fn held(&self) -> usize {
        self.lock().all
    }

    /// The message in `body`, of at most `limit` bytes, once all of it has arrived within `time`, and the
    /// room that it takes. A `caller` who is not known counts only with all others.
    pub(crate) async fn read<B: Body<Data = Bytes> + Unpin>(
        this: &Arc<Self>,
        caller: Option<VisitorAddress>,
        body: B,
        limit: usize,
        time: Duration,
    ) -> Result<(Vec<u8>, Taken), NotTaken> {
        let taken = Taken {
            messages: Arc::clone(this),
            caller,
            bytes: 0,
        };
        let read = timeout(time, collect(body, limit, taken)).await;
        read.unwrap_or(Err(NotTaken::TooSlow))
    }
}

/// The bytes of `body`, each piece of which is counted in `taken` as it arrives.
async fn collect<B: Body<Data = Bytes> + Unpin>(
    mut body: B,
    limit: usize,
    mut taken: Taken,
) -> Result<(Vec<u8>, Taken), NotTaken> {
    let mut message = Vec::new();
    while let Some(frame) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
        // What comes after a message, its trailers, is nobody's.
        let piece = frame.map_err(|_| NotTaken::Left)?;
        let piece = Frame::into_data(piece).unwrap_or_default();
        if message.len().saturating_add(piece.len()) > limit {
            return Err(NotTaken::TooLarge);
        }
        if !taken.add(piece.len()) {
            return Err(NotTaken::NoRoom);
        }
        message.extend_from_slice(&piece);
    }
    Ok((message, taken))
}

/// The room that a message takes, until this is dropped.
#[derive(Debug)]
pub(crate) struct Taken {
    messages: Arc<Messages>,
    caller: Option<VisitorAddress>,
    bytes: usize,
}

impl Taken {
    /// Takes room for `bytes` more, if there is any.
    fn add(&mut self, bytes: usize) -> bool {
        let mut held = self.messages.lock();
        let all = held.all.saturating_add(bytes);
        let own = self.caller.map(|caller| {
            let own = held.callers.get(&caller).copied().unwrap_or_default();
            (caller, own.saturating_add(bytes))
        });
        if all > self.messages.all || own.is_some_and(|(_, own)| own > self.messages.each) {
            return false;
        }
        held.all = all;
        held.callers.extend(own);
        drop(held);
        self.bytes = self.bytes.saturating_add(bytes);
        true
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let mut held = self.messages.lock();
        held.all = held.all.saturating_sub(self.bytes);
        if let Some(caller) = self.caller {
            let own = held.callers.remove(&caller).unwrap_or_default();
            let left = own.saturating_sub(self.bytes);
            if left > 0 {
                held.callers.insert(caller, left);
            }
        }
    }
}
