//! The places of the handlers of endpoints (specs/027-plugin-endpoints research R6).

use std::sync::Arc;
use std::time::Instant;

use application::extensions::outbound::HandlerPlace;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout_at;

/// So many places for handlers. Who waits for one takes no thread.
#[derive(Clone, Debug)]
pub struct HandlerPlaces(Arc<Semaphore>);

impl HandlerPlaces {
    /// So many free places.
    #[must_use]
    pub fn new(count: usize) -> Self {
        Self(Arc::new(Semaphore::new(count)))
    }

    /// Takes a place, as soon as one is free.
    pub async fn take(&self) -> TakenPlace {
        TakenPlace {
            places: self.clone(),
            permit: Arc::clone(&self.0).acquire_owned().await.ok(),
        }
    }
}

/// The place that a handler took. It is free again when this is dropped.
#[derive(Debug)]
pub struct TakenPlace {
    places: HandlerPlaces,
    /// `None` only while the handler waits, and after no place was free again in time.
    permit: Option<OwnedSemaphorePermit>,
}

/// Only for threads that may block, of a runtime of `tokio`.
impl HandlerPlace for TakenPlace {
    fn without<R>(&mut self, until: Instant, wait: impl FnOnce() -> R) -> Option<R> {
        self.permit = None;
        let result = wait();
        let again = timeout_at(until.into(), self.places.take());
        let again = Handle::current().block_on(again).ok()?;
        *self = again;
        Some(result)
    }
}
