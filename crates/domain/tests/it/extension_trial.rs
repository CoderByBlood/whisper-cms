//! The tests of plugins: the inputs of each event, and how a step compares with what it expects
//! (specs/024-extension-sdk/data-model.md, *Tests*).

use std::collections::{BTreeMap, BTreeSet};

use domain::content::{ContentKind, TypeSlug};
use domain::extension::trial::{
    Difference, Expectation, Inputs, Level, Line, Outcome, Step, StepResult, TestFile, Trial,
};
use domain::extension::{Capability, Ending, Event, EventName, HostCall, Need, Requests};
use domain::repository::CommitId;

fn text(value: &str) -> String {
    value.to_owned()
}

fn headers(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (text(name), text(value)))
        .collect()
}

#[test]
fn a_test_file_holds_its_tests_in_order_in_format_one() {
    let step = Step {
        inputs: Inputs::defaults(EventName::SystemStarted),
        expect: Expectation::default(),
    };
    let trial = |name: &str| Trial {
        name: text(name),
        steps: vec![step.clone()],
        ..Trial::default()
    };
    let file = TestFile {
        tests: vec![trial("one"), trial("two")],
    };
    assert_eq!(TestFile::FORMAT, 1);
    let names: Vec<&str> = file.tests.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["one", "two"]);
    assert_eq!(
        file.tests[0].steps[0].inputs.name(),
        EventName::SystemStarted
    );
    assert_eq!(file.tests[0].start, None);
}

#[test]
fn a_trial_grants_what_it_names_or_else_everything_requested() {
    let requests: Requests = [
        (Capability::Log, Need::Optional),
        (Capability::ObserveRequests, Need::Required),
    ]
    .into();
    let all: BTreeSet<Capability> = requests.keys().copied().collect();
    assert_eq!(Trial::default().granted(&requests), all);
    let some = Trial {
        grants: Some([Capability::ObserveRequests].into()),
        ..Trial::default()
    };
    assert_eq!(
        some.granted(&requests),
        [Capability::ObserveRequests].into()
    );
    let none = Trial {
        grants: Some(BTreeSet::new()),
        ..Trial::default()
    };
    assert!(none.granted(&requests).is_empty());
}

#[test]
fn the_defaults_are_the_events_that_a_server_builds_from_the_same_inputs() {
    let zeroes = CommitId::from_bytes([0; 20]);
    let expected = [
        Event::request("GET", "/", None, &[]),
        Event::content(&ContentKind::Post, "/"),
        Event::answering(200, &[]),
        Event::sent(200, 0, true, 0),
        Event::started(&zeroes),
        Event::stopping(&zeroes),
    ];
    for (name, event) in EventName::ALL.iter().zip(expected) {
        let inputs = Inputs::defaults(*name);
        assert_eq!(inputs.name(), *name);
        assert_eq!(inputs.event(), event, "{}", name.as_str());
    }
}

#[test]
fn given_inputs_are_the_events_that_a_server_builds_from_them() {
    let long = "a".repeat(5 << 10);
    let commit = CommitId::from_bytes([7; 20]);
    let gallery = ContentKind::Custom(TypeSlug::new("gallery").unwrap());
    let cases = [
        (
            Inputs::Request {
                method: text("POST"),
                path: text("/hello"),
                query: Some(text("a=1")),
                headers: headers(&[("user-agent", &long), ("cookie", "secret")]),
            },
            Event::request(
                "POST",
                "/hello",
                Some("a=1"),
                &[
                    ("cookie", b"secret".as_slice()),
                    ("user-agent", long.as_bytes()),
                ],
            ),
        ),
        (
            Inputs::Content {
                kind: gallery,
                address: text("/g/1/"),
            },
            Event::content(&gallery, "/g/1/"),
        ),
        (
            Inputs::Answering {
                status: 404,
                headers: headers(&[("content-type", "text/html")]),
            },
            Event::answering(404, &[("content-type", b"text/html".as_slice())]),
        ),
        (
            Inputs::Sent {
                status: 500,
                bytes: 12,
                complete: false,
                milliseconds: 3,
            },
            Event::sent(500, 12, false, 3),
        ),
        (
            Inputs::Started {
                commit: commit.clone(),
            },
            Event::started(&commit),
        ),
        (
            Inputs::Stopping {
                commit: commit.clone(),
            },
            Event::stopping(&commit),
        ),
    ];
    for (inputs, event) in cases {
        assert_eq!(inputs.event(), event);
    }
    let request = Inputs::Request {
        method: text("GET"),
        path: text("/"),
        query: None,
        headers: headers(&[("user-agent", &long)]),
    };
    assert_eq!(request.event().cut(), ["headers.user-agent"]);
}

#[test]
fn outcomes_have_names_and_over_budget_admits_either_limit() {
    for outcome in Outcome::ALL {
        assert_eq!(Outcome::named(outcome.as_str()), Some(*outcome));
        assert!(outcome.admits(*outcome));
    }
    assert_eq!(Outcome::named("done"), None);
    let names: Vec<&str> = Outcome::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(
        names,
        [
            "completed",
            "fault",
            "out-of-work",
            "out-of-time",
            "over-budget",
            "busy",
            "not-loaded",
            "not-subscribed",
            "quarantined",
        ]
    );
    assert!(Outcome::OverBudget.admits(Outcome::OutOfWork));
    assert!(Outcome::OverBudget.admits(Outcome::OutOfTime));
    assert!(!Outcome::OverBudget.admits(Outcome::Fault));
    assert!(!Outcome::OutOfWork.admits(Outcome::OutOfTime));
    let endings = [
        (Ending::Completed, Outcome::Completed),
        (Ending::Fault { reason: text("x") }, Outcome::Fault),
        (Ending::OutOfWork, Outcome::OutOfWork),
        (Ending::OutOfTime, Outcome::OutOfTime),
        (Ending::Busy, Outcome::Busy),
    ];
    for (ending, outcome) in endings {
        assert_eq!(Outcome::of(&ending), outcome);
    }
}

#[test]
fn levels_and_lines_have_names() {
    for level in Level::ALL {
        assert_eq!(Level::named(level.as_str()), Some(*level));
    }
    let names: Vec<&str> = Level::ALL.iter().map(|one| one.as_str()).collect();
    assert_eq!(names, ["debug", "info", "warning", "error"]);
    assert_eq!(Level::named("loud"), None);
    let line = Line {
        level: Level::Warning,
        text: text("say \"hi\""),
    };
    assert_eq!(line.to_string(), "warning \"say \\\"hi\\\"\"");
}

/// What a step found: a fault, two lines, one left out, a denial, and a call out of phase.
fn found() -> StepResult {
    StepResult {
        outcome: Outcome::Fault,
        fault: Some(text("panicked at src/lib.rs:4: boom")),
        lines: vec![
            Line {
                level: Level::Info,
                text: text("/hello"),
            },
            Line {
                level: Level::Error,
                text: text("bad"),
            },
        ],
        lines_left_out: 1,
        denied: [(Capability::Log, 2)].into(),
        out_of_phase: [(HostCall::EventsRead, 1)].into(),
        work: 41,
    }
}

fn difference(field: &str, expected: &str, found: &str) -> Difference {
    Difference {
        field: text(field),
        expected: text(expected),
        found: text(found),
    }
}

#[test]
fn only_what_is_expected_is_compared() {
    assert_eq!(Expectation::default().compare(&found()), []);
    let holds = Expectation {
        outcome: Some(Outcome::Fault),
        fault: Some(text("boom")),
        lines: Some(found().lines),
        lines_left_out: Some(1),
        denied: Some([(Capability::Log, 2)].into()),
        out_of_phase: Some([(HostCall::EventsRead, 1)].into()),
    };
    assert_eq!(holds.compare(&found()), []);
}

#[test]
fn every_difference_comes_in_the_order_of_the_fields() {
    let expected = Expectation {
        outcome: Some(Outcome::Completed),
        fault: Some(text("overflow")),
        lines: Some(vec![Line {
            level: Level::Info,
            text: text("/hello"),
        }]),
        lines_left_out: Some(0),
        denied: Some([(Capability::ObserveRequests, 1)].into()),
        out_of_phase: Some(BTreeMap::new()),
    };
    assert_eq!(
        expected.compare(&found()),
        [
            difference("outcome", "completed", "fault"),
            difference(
                "fault",
                "a reason with \"overflow\"",
                "\"panicked at src/lib.rs:4: boom\""
            ),
            difference(
                "lines",
                "[info \"/hello\"]",
                "[info \"/hello\", error \"bad\"]"
            ),
            difference("lines-left-out", "0", "1"),
            difference("denied.log", "0", "2"),
            difference("denied.observe-requests", "1", "0"),
            difference("out-of-phase.events.read", "0", "1"),
        ]
    );
}

#[test]
fn a_fault_is_expected_of_a_step_that_has_none() {
    let expected = Expectation {
        outcome: Some(Outcome::OverBudget),
        fault: Some(text("boom")),
        lines: Some(Vec::new()),
        ..Expectation::default()
    };
    let found = StepResult::not_run(Outcome::NotSubscribed);
    assert_eq!(found.work, 0);
    let differences = expected.compare(&found);
    assert_eq!(
        differences,
        [
            difference("outcome", "over-budget", "not-subscribed"),
            difference("fault", "a reason with \"boom\"", "no fault"),
        ]
    );
    assert_eq!(
        differences[0].to_string(),
        "outcome: expected over-budget, found not-subscribed"
    );
}
