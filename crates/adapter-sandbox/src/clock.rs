//! The time of an invocation: that in which a processor works on it, which is its own, and that by the
//! clock, which also passes while the computer does something else
//! (specs/021-extension-sandbox-host FR-007, FR-007a).

#[cfg(windows)]
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use application::extensions::Spent;
use domain::extension::Ending;

/// The part of its time that a call does not begin another portion in, as one over this: what it began
/// before then ends in time, also on a machine that takes several times as long as others.
const RESERVE: u32 = 20;

/// What an invocation has used of its time. It belongs to the thread that made it.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// When the invocation began, later by as long as it waited for services.
    began: Instant,
    /// What the thread had worked when the invocation began, and what it worked while that waited.
    before: Duration,
    /// The processor time that it may use.
    time: Duration,
    /// How long it may take by the clock.
    most: Duration,
}

impl Clock {
    /// That of an invocation that `began` to wait for its place then, and has it now. It may use `time` of
    /// a processor, and take until `clock` after it began.
    pub fn new(began: Instant, time: Duration, clock: Duration) -> Self {
        Self {
            began,
            before: worked(),
            time,
            most: clock,
        }
    }

    /// What was used so far.
    pub fn spent(&self) -> Spent {
        let clock = self.began.elapsed();
        Spent {
            // Never more than by the clock, however roughly the system measures.
            processor: worked().saturating_sub(self.before).min(clock),
            clock,
        }
    }

    /// How the invocation has to end now, if its time is over.
    pub fn over(&self) -> Option<Ending> {
        self.beyond(self.time)
    }

    /// As [`Self::over`], before another portion of work: that begins only if it can also end in time.
    pub fn over_soon(&self) -> Option<Ending> {
        self.beyond(self.time.saturating_sub(self.time / RESERVE))
    }

    /// How the invocation has to end when it may use `time` of a processor.
    fn beyond(&self, time: Duration) -> Option<Ending> {
        // Nothing uses more of one processor than passes by the clock, so that this is all that most
        // invocations need to look at.
        if self.began.elapsed() < time.min(self.most) {
            return None;
        }
        let Spent { processor, clock } = self.spent();
        if processor >= time {
            Some(Ending::OutOfTime)
        } else {
            (clock >= self.most).then_some(Ending::Overdue)
        }
    }

    /// Does `wait`, and lets the time stand still meanwhile.
    pub fn stand_still<R>(&mut self, wait: impl FnOnce() -> R) -> R {
        let (began, before) = (Instant::now(), worked());
        let result = wait();
        self.began += began.elapsed();
        self.before += worked().saturating_sub(before);
        result
    }
}

/// How long processors have worked on this thread.
#[cfg(unix)]
fn worked() -> Duration {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    // It is never negative.
    Duration::try_from(time).unwrap_or_default()
}

/// How long processors have worked on this thread. Windows gives the time only in steps of about 16 ms, but
/// counts the cycles exactly.
#[cfg(windows)]
fn worked() -> Duration {
    static IN_A_SECOND: OnceLock<u128> = OnceLock::new();
    let in_a_second = IN_A_SECOND.get_or_init(cycles_in_a_second);
    let nanoseconds = cycles() * NANOSECONDS / in_a_second;
    Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(u64::MAX))
}

#[cfg(windows)]
const NANOSECONDS: u128 = 1_000_000_000;

/// The cycles that processors have worked on this thread.
#[cfg(windows)]
fn cycles() -> u128 {
    let thread = winsafe::HTHREAD::GetCurrentThread();
    // It fails only for the threads of others.
    thread.QueryThreadCycleTime().unwrap_or_default().into()
}

/// The cycles of a second of work, as this thread works for some moments. The most of several tries counts, as
/// a pause in one makes them fewer: so nobody is ever said to have worked longer than they did.
#[cfg(windows)]
fn cycles_in_a_second() -> u128 {
    let tries = (0..5).map(|_| {
        let before = cycles();
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(1) {}
        let time = began.elapsed().as_nanos();
        (cycles() - before) * NANOSECONDS / time
    });
    tries.max().unwrap_or_default().max(1)
}
