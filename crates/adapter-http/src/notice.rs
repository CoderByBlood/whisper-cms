//! Taking the notices of the host of the site's repository (specs/039-live-content-updates contracts/http.md, research
//! R12). A notice says one thing, that something was pushed; what it holds is digested as it arrives, and neither kept
//! nor read.

use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

use application::telemetry::catalogue::GIT_NOTICES;
use application::telemetry::{Label, Metrics};
use domain::proof::{Pending, ProofKey, Unproven};
use hyper::HeaderMap;
use hyper::body::{Body, Frame, Incoming};
use jiff::Timestamp;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::budget::Asking;
use crate::pages::{self, Page};
use crate::respond::{Answered, Asks, Outcome, Site, named};
use crate::said::Said;
use crate::server::Limits;
use crate::stream::Content;

/// When to send a notice again for which there was no place.
const SOON: Duration = Duration::from_secs(1);

/// Whose notices a server takes, and whom it tells of them.
#[derive(Debug)]
pub struct Notices {
    key: ProofKey,
    tell: SyncSender<()>,
}

impl Notices {
    /// Takes those that `key` proves. For each, something is sent to `tell` if there is room, and nothing otherwise: many
    /// say no more than one.
    #[must_use]
    pub const fn new(key: ProofKey, tell: SyncSender<()>) -> Self {
        Self { key, tell }
    }
}

/// What takes the notices of a server.
pub(crate) struct Receiving {
    notices: Notices,
    bytes: u32,
    time: Duration,
    /// The places of the notices that are being read.
    places: Arc<Semaphore>,
    said: Said<&'static str>,
}

/// Why a notice is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotTaken {
    Unproven(Unproven),
    TooLarge,
    TooSlow,
    /// Too many others are being read.
    Busy,
    /// The sender left before its end.
    Left,
}

impl NotTaken {
    /// As the log and the metrics say it.
    const fn name(self) -> &'static str {
        match self {
            Self::Unproven(reason) => reason.as_str(),
            Self::TooLarge => "too_large",
            Self::TooSlow => "too_slow",
            Self::Busy => "busy",
            Self::Left => "left",
        }
    }

    fn answer(self) -> (Outcome, Page) {
        match self {
            Self::Unproven(_) => (Outcome::Unproven, pages::unproven()),
            Self::TooLarge => (Outcome::BodyTooLarge, pages::body_too_large()),
            Self::TooSlow => (Outcome::MessageTooSlow, pages::message_too_slow()),
            Self::Busy => (Outcome::NoticeBusy, pages::not_now(Some(SOON))),
            // Most often nobody is left to read it.
            Self::Left => (
                Outcome::Unreadable,
                pages::bad_request("The request is not complete."),
            ),
        }
    }
}

impl Receiving {
    pub(crate) fn new(notices: Notices, limits: &Limits) -> Self {
        Self {
            notices,
            bytes: limits.notice_bytes,
            time: limits.message_time,
            places: Arc::new(Semaphore::new(usize::from(limits.notices))),
            said: Said::default(),
        }
    }

    /// Reads the notice in `body` with `headers`, which came at `moment`, and is counted as `asking` over HTTP/2.
    async fn take(
        &self,
        headers: &HeaderMap,
        body: Incoming,
        moment: Timestamp,
        asking: Option<&Asking>,
    ) -> Result<(), NotTaken> {
        if body.size_hint().lower() > u64::from(self.bytes) {
            return Err(NotTaken::TooLarge);
        }
        // What can be judged without the message is judged before any of it is read.
        let pending = self.notices.key.begin(&named(headers), moment);
        let pending = pending.map_err(NotTaken::Unproven)?;
        let _place = self.places.try_acquire().map_err(|_| NotTaken::Busy)?;
        if let Some(asking) = asking {
            asking.reads(self.bytes as usize);
        }
        let read = timeout(self.time, digest(body, self.bytes as usize, pending)).await;
        let pending = read.unwrap_or(Err(NotTaken::TooSlow))?;
        pending.end().map_err(NotTaken::Unproven)
    }
}

/// `pending` once all of `body` was read, of at most `limit` bytes.
async fn digest(
    mut body: Incoming,
    limit: usize,
    mut pending: Pending,
) -> Result<Pending, NotTaken> {
    let mut left = limit;
    while let Some(frame) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
        // What comes after a message, its trailers, is nobody's.
        let piece = frame.map_err(|_| NotTaken::Left)?;
        let piece = Frame::into_data(piece).unwrap_or_default();
        left = left.checked_sub(piece.len()).ok_or(NotTaken::TooLarge)?;
        pending.read(&piece);
    }
    Ok(pending)
}

/// Answers `asks` with this `body`, a notice that `receiving` takes. The sender does not learn what is fetched, or when.
pub(crate) async fn answer<A, P, C, M, F, S>(
    site: &Site<A, P, C, M>,
    receiving: &Receiving,
    (asks, body): (Asks, Incoming),
    asking: Option<&Asking>,
) -> Answered<F, S>
where
    C: Fn() -> Timestamp,
    M: Metrics,
{
    let moment = (site.clock)();
    let taken = receiving.take(&asks.headers, body, moment, asking).await;
    let outcome = taken.map_or_else(NotTaken::name, |()| "taken");
    site.metrics
        .add(&GIT_NOTICES, 1, &[Label::new("outcome", outcome)]);
    let _inside = asks.span.enter();
    let (outcome, page) = match taken {
        Ok(()) => {
            // One that waits already says the same.
            let _ = receiving.notices.tell.try_send(());
            tracing::info!("a notice of new commits was taken");
            (Outcome::Notice, pages::taken())
        }
        Err(why) => {
            if receiving.said.says(outcome) {
                tracing::warn!(reason = outcome, "a notice of new commits was refused");
            }
            why.answer()
        }
    };
    let reply = (outcome, page.map(Content::Ready));
    Answered::by_server(reply, taken.is_err())
}
