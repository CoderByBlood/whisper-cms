//! The order in which a running server looks and tidies (specs/039-live-content-updates research R5, R9).

use std::time::{Duration, Instant};

use application::live::{Turn, Turns};

const MINUTE: Duration = Duration::from_mins(1);
const QUIET: Duration = Duration::from_secs(10);

#[test]
fn it_looks_each_minute_and_tidies_once_nothing_new_came_for_ten_seconds() {
    let start = Instant::now();
    let mut turns = Turns::new(MINUTE, start);
    assert_eq!(turns.next(), (Turn::Look, start + MINUTE));
    let now = start + MINUTE;
    turns.looked(now, false);
    assert_eq!(turns.next(), (Turn::Look, now + MINUTE));
    let now = now + MINUTE;
    turns.looked(now, true);
    assert_eq!(turns.next(), (Turn::Tidy, now + QUIET));
    // Another one soon afterwards puts it off, and one that brings nothing does not.
    let later = now + QUIET / 2;
    turns.looked(later, true);
    turns.looked(later + QUIET / 2, false);
    assert_eq!(turns.next(), (Turn::Tidy, later + QUIET));
    turns.tidied(QUIET / 10);
    assert_eq!(turns.next(), (Turn::Look, later + QUIET / 2 + MINUTE));
}

#[test]
fn it_tidies_after_twenty_changes_however_soon_they_come() {
    let start = Instant::now();
    let mut turns = Turns::new(MINUTE, start);
    let mut now = start;
    for _ in 0..19 {
        now += QUIET / 10;
        turns.looked(now, true);
        assert_eq!(turns.next(), (Turn::Tidy, now + QUIET));
    }
    now += QUIET / 10;
    turns.looked(now, true);
    assert_eq!(turns.next(), (Turn::Tidy, now));
    turns.tidied(QUIET / 10);
    assert_eq!(turns.next(), (Turn::Look, now + MINUTE));
}

#[test]
fn it_is_quiet_for_four_times_as_long_as_the_last_tidying_and_looks_meanwhile() {
    let start = Instant::now();
    let mut turns = Turns::new(MINUTE, start);
    turns.looked(start, true);
    turns.tidied(QUIET);
    turns.looked(start, true);
    assert_eq!(turns.next(), (Turn::Tidy, start + QUIET * 4));
    turns.tidied(QUIET * 2);
    turns.looked(start, true);
    assert_eq!(turns.next(), (Turn::Look, start + MINUTE));
    turns.looked(start + MINUTE, false);
    assert_eq!(turns.next(), (Turn::Tidy, start + QUIET * 8));
}
