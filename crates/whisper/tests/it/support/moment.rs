//! What appears while a server runs, for tests that must ask it before and after.

#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test fails by panicking"
)]

use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};

/// Gives `start` a moment that is soon to come, asks what it starts over and over by `ask`, and gives each answer to
/// `check`, with whether the moment had come. Ends with what was started, once an answer from before the moment and one
/// from after it were checked. On a slow machine, a server may be there only after its moment: then another is started,
/// with more time.
pub fn before_and_after<T, A>(
    start: impl Fn(Timestamp) -> T,
    ask: impl Fn(&T) -> A,
    mut check: impl FnMut(A, bool),
) -> T {
    for ahead in [8, 16, 32, 64] {
        // A moment of a whole second, as content has it.
        let now = Timestamp::now().as_second();
        let moment = Timestamp::from_second(now).unwrap() + SignedDuration::from_secs(ahead);
        let started = start(moment);
        let (mut was_before, began) = (false, Instant::now());
        loop {
            let asked = Timestamp::now();
            let answer = ask(&started);
            let answered = Timestamp::now();
            if answered < moment {
                check(answer, false);
                was_before = true;
            } else if asked >= moment {
                check(answer, true);
                break;
            }
            assert!(began.elapsed() < Duration::from_mins(2));
            thread::sleep(Duration::from_millis(50));
        }
        if was_before {
            return started;
        }
    }
    panic!("every server started too late");
}
