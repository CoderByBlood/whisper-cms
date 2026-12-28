//! What is remembered about visitors: how much of their allowance they have used, and how many
//! connections they have open (specs/019-ingress-controller research R4, R5, and R7).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use domain::ingress::{RateLimit, VisitorAddress};
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::time::sleep;

/// What is in `mutex`. Nothing here panics while holding one.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `time` in nanoseconds, of which 64 bits hold 584 years.
fn nanoseconds(time: Duration) -> u64 {
    u64::try_from(time.as_nanos()).unwrap_or(u64::MAX)
}

/// When the allowance of each visitor is full again, in nanoseconds since any one moment: 8 bytes
/// where a `Duration` takes 16.
#[derive(Default)]
struct Remembered {
    full_at: HashMap<VisitorAddress, u64>,
    /// Those in `full_at` while it is emptied and filled again. It is kept, as the system's
    /// allocator may keep such a large piece of memory for each thread that asks for one.
    scratch: Vec<(VisitorAddress, u64)>,
}

impl Remembered {
    /// Forgets the visitors who have their full allowance at `now`, and if more than `most` are
    /// left, the quarter of `most` who are nearest to theirs: they lose the least.
    ///
    /// Empties the table and fills it again. Only then are the places of those forgotten free, and
    /// a table that runs out of free places doubles however few it holds.
    fn forget(&mut self, most: usize, now: u64) {
        self.scratch.extend(self.full_at.drain());
        self.scratch.retain(|(_, full)| *full > now);
        if self.scratch.len() > most {
            let quarter = (most / 4).max(1);
            self.scratch
                .select_nth_unstable_by_key(quarter.saturating_sub(1), |(_, full)| *full);
            self.scratch.drain(..quarter);
        }
        self.full_at.shrink_to(self.scratch.len());
        self.full_at.extend(self.scratch.drain(..));
    }
}

/// The allowances of the visitors who have not their full one.
pub(super) struct Allowances {
    /// The most visitors to remember.
    most: usize,
    started: Instant,
    /// Interior mutability: requests on every thread use it, each for one look-up.
    remembered: Mutex<Remembered>,
}

impl Allowances {
    pub(super) fn new(most: usize) -> Self {
        Self {
            most,
            started: Instant::now(),
            remembered: Mutex::default(),
        }
    }

    /// Uses one request of the allowance that `visitor` has by `limit`, or gives the time until they have one. What was
    /// used by another limit is still used.
    pub(super) fn admit(&self, limit: RateLimit, visitor: VisitorAddress) -> Result<(), Duration> {
        let mut remembered = lock(&self.remembered);
        let now = self.started.elapsed();
        let known = remembered.full_at.get(&visitor).copied();
        limit
            .admit(Duration::from_nanos(known.unwrap_or_default()), now)
            .map(|next| {
                remembered.full_at.insert(visitor, nanoseconds(next));
                if remembered.full_at.len() > self.most {
                    remembered.forget(self.most, nanoseconds(now));
                }
            })
    }

    /// Forgets the visitors who have their full allowance again, and gives their memory back.
    fn forget(&self) {
        let mut remembered = lock(&self.remembered);
        let now = nanoseconds(self.started.elapsed());
        remembered.forget(self.most, now);
        let left = remembered.full_at.len();
        remembered.scratch.shrink_to(left);
    }
}

/// Forgets visitors from time to time, so that an idle server does not keep them.
pub(crate) struct Forgetting(Arc<Allowances>);

impl Forgetting {
    pub(super) fn of(allowances: &Arc<Allowances>) -> Self {
        Self(Arc::clone(allowances))
    }

    /// Forgets every `interval`, until the runtime ends.
    pub(crate) async fn every(self, interval: Duration) {
        loop {
            sleep(interval).await;
            self.0.forget();
        }
    }
}

/// The open connections of each visitor who has one.
pub(super) struct Connections {
    /// The most that one visitor may have.
    most: u16,
    /// Interior mutability: connections end on every thread.
    open: Mutex<HashMap<VisitorAddress, u16>>,
}

impl Connections {
    pub(super) fn new(most: u16) -> Self {
        Self {
            most,
            open: Mutex::default(),
        }
    }

    /// A place for one more connection of `visitor`, if there is one.
    pub(super) fn place(this: &Arc<Self>, visitor: VisitorAddress) -> Option<Place> {
        let mut open = lock(&this.open);
        let count = open.get(&visitor).copied().unwrap_or_default();
        (count < this.most).then(|| {
            open.insert(visitor, count.saturating_add(1));
            Place(Some((Arc::clone(this), visitor)))
        })
    }
}

/// A connection's place among those of its visitor, given back when it is dropped; or no visitor's.
pub(crate) struct Place(Option<(Arc<Connections>, VisitorAddress)>);

impl Place {
    pub(super) const fn unlimited() -> Self {
        Self(None)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Some((connections, visitor)) = self.0.take() {
            let mut open = lock(&connections.open);
            let left = open
                .remove(&visitor)
                .map_or(0, |count| count.saturating_sub(1));
            if left > 0 {
                open.insert(visitor, left);
            }
        }
    }
}

/// The answers that one visitor has begun.
struct Turns {
    /// Places among those that are being prepared.
    preparing: Semaphore,
    /// Places among those that are not wholly sent.
    unfinished: Semaphore,
}

/// The answers that each visitor has begun, so that none can keep the server's workers, or its memory,
/// to themselves (research R16).
pub(super) struct Shares {
    preparing: usize,
    unfinished: usize,
    /// The visitors with an answer begun or waited for, and how many of those.
    /// Interior mutability: requests on every thread use it, each for two look-ups.
    visitors: Mutex<HashMap<VisitorAddress, (Arc<Turns>, usize)>>,
}

impl Shares {
    pub(super) fn new(preparing: usize, unfinished: usize) -> Self {
        Self {
            preparing,
            unfinished,
            visitors: Mutex::default(),
        }
    }

    /// Waits until `visitor` may begin another answer.
    pub(super) async fn take(this: &Arc<Self>, visitor: VisitorAddress) -> Share {
        let turns = {
            let mut visitors = lock(&this.visitors);
            let (turns, count) = visitors.entry(visitor).or_insert_with(|| {
                let turns = Turns {
                    preparing: Semaphore::new(this.preparing),
                    unfinished: Semaphore::new(this.unfinished),
                };
                (Arc::new(turns), 0)
            });
            *count = count.saturating_add(1);
            Arc::clone(turns)
        };
        let mut share = Share {
            shares: Arc::clone(this),
            visitor,
            turns,
            taken: false,
        };
        // It is never closed.
        let taken = share.turns.unfinished.acquire().await;
        let _ = taken.map(SemaphorePermit::forget);
        share.taken = true;
        share
    }
}

/// An answer that a visitor has begun, until it is dropped.
pub(crate) struct Share {
    shares: Arc<Shares>,
    visitor: VisitorAddress,
    turns: Arc<Turns>,
    /// Whether it has its place, or waits for one.
    taken: bool,
}

impl Share {
    /// Waits until this visitor may have another answer prepared.
    pub(crate) async fn prepare(&self) -> Preparing {
        let taken = self.turns.preparing.acquire().await;
        let _ = taken.map(SemaphorePermit::forget);
        Preparing(Arc::clone(&self.turns))
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.turns.unfinished.add_permits(usize::from(self.taken));
        let mut visitors = lock(&self.shares.visitors);
        let left = visitors.get_mut(&self.visitor).map_or(0, |(_, count)| {
            *count = count.saturating_sub(1);
            *count
        });
        if left == 0 {
            visitors.remove(&self.visitor);
        }
    }
}

/// An answer that is being prepared, until it is dropped.
pub(crate) struct Preparing(Arc<Turns>);

impl Drop for Preparing {
    fn drop(&mut self) {
        self.0.preparing.add_permits(1);
    }
}
