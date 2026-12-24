//! Contract tests of how much of an extension gets into the log
//! (specs/021-extension-sandbox-host/data-model.md `Voice`).

use std::time::Duration;

use domain::extension::{Allowance, Voice, Warning};
use proptest::prelude::*;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn allowance(lines: usize, say_left_out: bool) -> Allowance {
    Allowance {
        lines,
        say_left_out,
    }
}

#[test]
fn a_hundred_lines_a_minute_are_written() {
    let (voice, first) = Voice::default().allow(at(10), 60, false);
    assert_eq!(first, allowance(60, false));
    let (voice, second) = voice.allow(at(11), 60, false);
    assert_eq!(second, allowance(40, true));
    // That lines are missing is said once.
    let (voice, third) = voice.allow(at(69), 5, false);
    assert_eq!(third, allowance(0, false));
    let (_, next_minute) = voice.allow(at(70), 101, false);
    assert_eq!(next_minute, allowance(100, true));
}

#[test]
fn what_an_invocation_left_out_is_said_too() {
    let (voice, first) = Voice::default().allow(Duration::ZERO, 20, true);
    assert_eq!(first, allowance(20, true));
    assert_eq!(voice.allow(at(1), 20, true).1, allowance(20, false));
}

#[test]
fn nothing_to_write_is_no_matter() {
    assert_eq!(
        Voice::default().allow(at(5), 0, false).1,
        allowance(0, false)
    );
}

#[test]
fn that_it_is_slow_is_said_once_a_minute() {
    let (voice, first) = Voice::default().warn(Warning::Slow, at(10));
    let (voice, second) = voice.warn(Warning::Slow, at(69));
    // A new minute of lines does not make it news.
    let (voice, _) = voice.allow(at(69), 1, false);
    let (voice, third) = voice.warn(Warning::Slow, at(69));
    let (_, fourth) = voice.warn(Warning::Slow, at(70));
    assert_eq!([first, second, third, fourth], [true, false, false, true]);
}

#[test]
fn a_call_out_of_phase_is_said_once_a_minute_apart_from_slowness() {
    let (voice, first) = Voice::default().warn(Warning::OutOfPhase, at(10));
    let (voice, slow) = voice.warn(Warning::Slow, at(11));
    let (voice, second) = voice.warn(Warning::OutOfPhase, at(69));
    let (voice, _) = voice.allow(at(69), 1, false);
    let (voice, third) = voice.warn(Warning::OutOfPhase, at(69));
    let (_, fourth) = voice.warn(Warning::OutOfPhase, at(70));
    assert_eq!(
        [first, slow, second, third, fourth],
        [true, true, false, false, true]
    );
}

#[test]
fn a_refused_proposal_is_said_once_a_minute_apart_from_the_rest() {
    let (voice, first) = Voice::default().warn(Warning::Refused, at(10));
    let (voice, slow) = voice.warn(Warning::Slow, at(11));
    let (voice, second) = voice.warn(Warning::Refused, at(69));
    let (voice, phase) = voice.warn(Warning::OutOfPhase, at(69));
    let (_, third) = voice.warn(Warning::Refused, at(70));
    assert_eq!(
        [first, slow, second, phase, third],
        [true, true, false, true, true]
    );
}

#[test]
fn every_warning_is_said_once_a_minute_whatever_else_is_said() {
    let round = |voice: Voice, now: u64| {
        Warning::ALL
            .into_iter()
            .fold((voice, 0), |(voice, said), one| {
                let (voice, say) = voice.warn(one, at(now));
                (voice, said + usize::from(say))
            })
    };
    let (voice, first) = round(Voice::default(), 1);
    let (voice, second) = round(voice, 60);
    let (_, third) = round(voice, 61);
    let all = Warning::ALL.len();
    assert_eq!([first, second, third], [all, 0, all]);
}

proptest! {
    #[test]
    fn no_minute_that_began_has_more(
        wishes in prop::collection::vec((0_u64..20_000, 0_usize..50, any::<bool>()), 1..200),
    ) {
        let mut voice = Voice::default();
        let mut now = Duration::ZERO;
        let mut minute: Option<(Duration, usize, usize)> = None;
        for (later, wanted, left_out) in wishes {
            now += Duration::from_millis(later);
            let (next, allowed) = voice.allow(now, wanted, left_out);
            voice = next;
            prop_assert!(allowed.lines <= wanted);
            let (began, written, said) = minute
                .filter(|(began, ..)| now < *began + Voice::MINUTE)
                .unwrap_or((now, 0, 0));
            let (written, said) = (written + allowed.lines, said + usize::from(allowed.say_left_out));
            prop_assert!(written <= Voice::LINES);
            prop_assert!(said <= 1);
            if allowed.lines < wanted || left_out {
                prop_assert_eq!(said, 1);
            }
            minute = Some((began, written, said));
        }
    }
}
