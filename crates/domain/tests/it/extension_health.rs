//! Contract tests of quarantine (specs/021-extension-sandbox-host/data-model.md `Health`).

use std::time::Duration;

use domain::extension::{Admission, Ending, Health, QuarantineChange};
use proptest::prelude::*;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_mins(1);

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// Invokes once, with the given ending. Gives whether it was admitted, and what changed.
fn once(
    health: Health,
    ending: &Ending,
    now: Duration,
) -> (Health, Result<Option<QuarantineChange>, Duration>) {
    match health.admit(now) {
        (health, Ok(admission)) => {
            let (health, change) = health.after(admission, ending, now);
            (health, Ok(change))
        }
        (health, Err(until)) => (health, Err(until)),
    }
}

/// A health after a quarantine began at `now`.
fn resting(now: Duration) -> Health {
    (0..Health::FAILURES).fold(Health::default(), |health, _| {
        once(health, &Ending::OutOfWork, now).0
    })
}

/// The trial at `now` of one whose quarantine is over.
fn trial(health: Health, now: Duration) -> (Health, Option<Admission>) {
    let (health, admission) = health.admit(now);
    (health, admission.ok())
}

#[test]
fn five_failures_in_a_minute_begin_a_quarantine() {
    let mut health = Health::default();
    for second in 0..4 {
        let (next, change) = once(health, &Ending::OutOfTime, at(second * 14));
        assert_eq!(change, Ok(None));
        health = next;
    }
    let (health, change) = once(health, &Ending::OutOfTime, at(59));
    assert_eq!(change, Ok(Some(QuarantineChange::Began { wait: MINUTE })));
    assert_eq!(health.admit(at(118)).1, Err(at(119)));
}

#[test]
fn failures_that_are_a_minute_apart_do_not_count_together() {
    let mut health = Health::default();
    for number in 0..100 {
        let (next, change) = once(health, &Ending::OutOfWork, at(number * 15));
        assert_eq!(change, Ok(None), "failure {number}");
        health = next;
    }
}

#[test]
fn what_is_no_failure_does_not_count() {
    let mut health = Health::default();
    for ending in [Ending::Completed, Ending::Busy].iter().cycle().take(20) {
        let (next, change) = once(health, ending, SECOND);
        assert_eq!(change, Ok(None));
        health = next;
    }
    assert_eq!(health, Health::default());
}

#[test]
fn one_trial_decides_about_the_end() {
    let (health, admission) = trial(resting(SECOND), at(61));
    assert!(admission.is_some_and(|one| one.is_trial()));
    // No second one beside it.
    let (health, beside) = health.admit(at(61));
    assert_eq!(beside, Err(at(61) + Health::TRIAL));
    let ended = admission.map(|one| health.after(one, &Ending::Completed, at(61)));
    assert_eq!(
        ended,
        Some((Health::default(), Some(QuarantineChange::Ended)))
    );
    let (_, ordinary) = trial(Health::default(), at(61));
    assert!(ordinary.is_some_and(|one| !one.is_trial()));
}

#[test]
fn each_failed_trial_doubles_the_wait_up_to_an_hour() {
    let mut health = resting(Duration::ZERO);
    let mut now = MINUTE;
    for minutes in [2, 4, 8, 16, 32, 60, 60] {
        let wait = Duration::from_mins(minutes);
        let fault = Ending::Fault {
            reason: String::new(),
        };
        let (next, change) = once(health, &fault, now);
        assert_eq!(change, Ok(Some(QuarantineChange::Extended { wait })));
        now += wait;
        health = next;
    }
    // After a success the first wait is a minute again.
    let (health, change) = once(health, &Ending::Completed, now);
    assert_eq!(change, Ok(Some(QuarantineChange::Ended)));
    assert_eq!(health, Health::default());
}

#[test]
fn answers_that_cannot_be_used_count_as_other_failures_do() {
    let bad = Ending::BadAnswer {
        reason: "there is none".to_owned(),
    };
    let health = (0..Health::FAILURES).fold(Health::default(), |health, _| {
        once(health, &bad, Duration::ZERO).0
    });
    assert_eq!(health, resting(Duration::ZERO));
    let (_, change) = once(health, &bad, MINUTE);
    let wait = 2 * MINUTE;
    assert_eq!(change, Ok(Some(QuarantineChange::Extended { wait })));
}

#[test]
fn a_trial_without_a_place_is_none() {
    let (health, change) = once(resting(Duration::ZERO), &Ending::Busy, MINUTE);
    assert_eq!(change, Ok(None));
    let (_, change) = once(health, &Ending::OutOfTime, MINUTE);
    let wait = 2 * MINUTE;
    assert_eq!(change, Ok(Some(QuarantineChange::Extended { wait })));
}

/// What uses up a part that another plugin left it is not to blame (specs/081-plugin-events FR-019), nor is what the clock
/// stopped (specs/021-extension-sandbox-host FR-023).
#[test]
fn what_is_nobodys_fault_counts_neither_way() {
    for ending in [Ending::UsedUp, Ending::Overdue] {
        counts_neither_way(&ending);
    }
}

fn counts_neither_way(ending: &Ending) {
    let working = (0..100).fold(Health::default(), |health, second| {
        let (health, change) = once(health, ending, at(second));
        assert_eq!(change, Ok(None));
        health
    });
    assert_eq!(working, Health::default());
    let (health, change) = once(resting(Duration::ZERO), ending, MINUTE);
    assert_eq!(change, Ok(None));
    let (_, change) = once(health, &Ending::Completed, MINUTE);
    assert_eq!(change, Ok(Some(QuarantineChange::Ended)));
}

#[test]
fn a_trial_of_which_nothing_is_heard_is_given_up() {
    let (health, lost) = trial(resting(Duration::ZERO), MINUTE);
    let (health, early) = trial(health, MINUTE + at(4));
    assert_eq!(early, None);
    let (health, second) = trial(health, MINUTE + Health::TRIAL);
    assert!(second.is_some_and(|one| one.is_trial()));
    // The lost one is heard of after all, and changes nothing.
    let end = MINUTE + Health::TRIAL;
    let after = lost.map(|one| health.clone().after(one, &Ending::Completed, end));
    assert_eq!(after, Some((health, None)));
}

#[test]
fn what_began_before_a_quarantine_changes_nothing_in_it() {
    let (_, before) = trial(Health::default(), Duration::ZERO);
    let quarantined = resting(Duration::ZERO);
    let (on_trial, _) = trial(quarantined.clone(), MINUTE);
    for health in [quarantined, on_trial] {
        for ending in [Ending::Completed, Ending::OutOfWork] {
            let after = before.map(|one| health.clone().after(one, &ending, MINUTE));
            assert_eq!(after, Some((health.clone(), None)));
        }
    }
}

#[test]
fn an_extension_that_always_fails_runs_ten_times_in_an_hour() {
    let mut health = Health::default();
    let mut admitted = 0;
    for second in 0..3600 {
        let (next, outcome) = once(health, &Ending::OutOfWork, at(second));
        admitted += u32::from(outcome.is_ok());
        health = next;
    }
    assert_eq!(admitted, 10);
}

/// What a caller does next, and how many milliseconds later.
#[derive(Clone, Debug)]
enum Step {
    Admit,
    End(usize, Ending),
}

fn steps() -> impl Strategy<Value = Vec<(u64, Step)>> {
    let ending = prop::sample::select(vec![
        Ending::Completed,
        Ending::Busy,
        Ending::OutOfWork,
        Ending::OutOfTime,
    ]);
    let step = prop_oneof![
        Just(Step::Admit),
        (any::<prop::sample::Index>(), ending).prop_map(|(i, end)| Step::End(i.index(8), end)),
    ];
    let later = prop_oneof![0_u64..50, 900_u64..1_100, 50_000_u64..4_000_000];
    prop::collection::vec((later, step), 1..200)
}

proptest! {
    #[test]
    fn whatever_callers_do_the_rules_hold(steps in steps()) {
        let mut health = Health::default();
        let mut now = Duration::ZERO;
        let mut running: Vec<Admission> = Vec::new();
        let mut until: Option<Duration> = None;
        let mut last_trial: Option<Duration> = None;
        for (later, step) in steps {
            now += Duration::from_millis(later);
            match step {
                Step::Admit => {
                    let (next, admission) = health.admit(now);
                    health = next;
                    if let Some(until) = until {
                        prop_assert!(admission.is_err() || now >= until, "admitted while resting");
                    }
                    if let Ok(admission) = admission {
                        prop_assert_eq!(admission.is_trial(), until.is_some());
                        if admission.is_trial() {
                            let free = last_trial.is_none_or(|then| now >= then + Health::TRIAL);
                            prop_assert!(free, "two trials at a time");
                            last_trial = Some(now);
                        }
                        running.push(admission);
                    }
                }
                Step::End(index, ending) => {
                    if index >= running.len() {
                        continue;
                    }
                    let admission = running.swap_remove(index);
                    let (next, change) = health.after(admission, &ending, now);
                    health = next;
                    match change {
                        Some(QuarantineChange::Began { wait }) => {
                            prop_assert_eq!(wait, Health::FIRST_WAIT);
                            prop_assert!(until.is_none() && ending.is_failure());
                            until = Some(now + wait);
                        }
                        Some(QuarantineChange::Extended { wait }) => {
                            prop_assert!(wait > Health::FIRST_WAIT && wait <= Health::LONGEST_WAIT);
                            let minutes = wait.as_secs() / 60;
                            prop_assert!(minutes == 60 || minutes.is_power_of_two());
                            prop_assert!(admission.is_trial() && ending.is_failure());
                            (until, last_trial) = (Some(now + wait), None);
                        }
                        Some(QuarantineChange::Ended) => {
                            prop_assert!(admission.is_trial() && ending == Ending::Completed);
                            (until, last_trial) = (None, None);
                        }
                        // The trial that found no place makes room for the next one.
                        None if admission.is_trial() && ending == Ending::Busy => last_trial = None,
                        None => {}
                    }
                }
            }
        }
    }
}
