//! Test files of plugins: every key with its default, and every refusal with its line and column
//! (specs/024-extension-sdk/contracts/test-file.md).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "a test fails by panicking, and the whole file is one value"
)]

use std::collections::BTreeMap;
use std::path::Path;

use adapter_config::{TestFileProblem, TomlFiles, test_file};
use application::configuration::Position;
use application::extensions::parse_manifest;
use domain::content::{ContentKind, TypeSlug};
use domain::extension::trial::{Expectation, Inputs, Level, Line, Outcome, Step, TestFile, Trial};
use domain::extension::{Capability, EventName, HostCall, Manifest};
use domain::repository::CommitId;

/// The manifest of a plugin that subscribes to `event` and requests `capabilities` (TOML tables).
fn manifest(event: &str, capabilities: &str) -> Manifest {
    let text = format!(
        "schema = 1\nid = \"acme/hello\"\nversion = \"1.0.0\"\nkind = \"plugin\"\n\
         host_interface = \"^0.3\"\nevents = [\"{event}\"]\n{capabilities}"
    );
    parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

/// A plugin that may log, and must observe requests.
fn hello() -> Manifest {
    manifest(
        "request.received",
        "[capabilities.log]\nneed = \"optional\"\n\
         [capabilities.observe-requests]\nneed = \"required\"\n",
    )
}

fn read(text: &str) -> TestFile {
    match test_file(text, &hello()) {
        Ok(file) => file,
        Err(problems) => panic!("refused: {problems:?}"),
    }
}

/// The problems of `text` as `line:column: message`.
fn refused(text: &str, manifest: &Manifest) -> Vec<String> {
    match test_file(text, manifest) {
        Ok(file) => panic!("accepted: {file:?}"),
        Err(problems) => problems.iter().map(ToString::to_string).collect(),
    }
}

fn line(level: Level, text: &str) -> Line {
    Line {
        level,
        text: text.to_owned(),
    }
}

#[test]
fn every_key_is_read() {
    let text = r#"format = 1

[[test]]
name = "everything"
grants = ["log", "observe-requests"]
start = { outcome = "completed", lines = [{ level = "debug", text = "ready" }] }

[[test.step]]
send = "request.received"
method = "POST"
path = "/hello"
query = "a=1"
headers = { User-Agent = "test", cookie = "x" }
expect.outcome = "fault"
expect.fault = "boom"
expect.lines = [{ level = "info", text = "/hello" }, { level = "warning", text = "w" }]
expect.lines-left-out = 2
expect.denied = { log = 1 }
expect.out-of-phase = { "log.write" = 1, "events.read" = 3 }

[[test.step]]
send = "content.resolved"
kind = "gallery"
address = "/g/1/"

[[test.step]]
send = "response.answering"
status = 404
headers = { content-type = "text/html" }
expect = { outcome = "over-budget" }

[[test.step]]
send = "response.sent"
status = 500
bytes = 12
complete = false
milliseconds = 3

[[test.step]]
send = "system.started"
commit = "0123456789abcdef0123456789abcdef01234567"

[[test.step]]
send = "system.stopping"
commit = "0123456789abcdef0123456789abcdef01234567"
expect.outcome = "not-subscribed"
"#;
    let commit = CommitId::parse("0123456789abcdef0123456789abcdef01234567").unwrap();
    let headers = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    let expected = TestFile {
        tests: vec![Trial {
            name: "everything".to_owned(),
            grants: Some([Capability::Log, Capability::ObserveRequests].into()),
            start: Some(Expectation {
                outcome: Some(Outcome::Completed),
                lines: Some(vec![line(Level::Debug, "ready")]),
                ..Expectation::default()
            }),
            steps: vec![
                Step {
                    inputs: Inputs::Request {
                        method: "POST".to_owned(),
                        path: "/hello".to_owned(),
                        query: Some("a=1".to_owned()),
                        headers: headers(&[("cookie", "x"), ("user-agent", "test")]),
                    },
                    expect: Expectation {
                        outcome: Some(Outcome::Fault),
                        fault: Some("boom".to_owned()),
                        lines: Some(vec![line(Level::Info, "/hello"), line(Level::Warning, "w")]),
                        lines_left_out: Some(2),
                        denied: Some([(Capability::Log, 1)].into()),
                        out_of_phase: Some(
                            [(HostCall::LogWrite, 1), (HostCall::EventsRead, 3)].into(),
                        ),
                    },
                },
                Step {
                    inputs: Inputs::Content {
                        kind: ContentKind::Custom(TypeSlug::new("gallery").unwrap()),
                        address: "/g/1/".to_owned(),
                    },
                    expect: Expectation::default(),
                },
                Step {
                    inputs: Inputs::Answering {
                        status: 404,
                        headers: headers(&[("content-type", "text/html")]),
                    },
                    expect: Expectation {
                        outcome: Some(Outcome::OverBudget),
                        ..Expectation::default()
                    },
                },
                Step {
                    inputs: Inputs::Sent {
                        status: 500,
                        bytes: 12,
                        complete: false,
                        milliseconds: 3,
                    },
                    expect: Expectation::default(),
                },
                Step {
                    inputs: Inputs::Started {
                        commit: commit.clone(),
                    },
                    expect: Expectation::default(),
                },
                Step {
                    inputs: Inputs::Stopping { commit },
                    expect: Expectation {
                        outcome: Some(Outcome::NotSubscribed),
                        ..Expectation::default()
                    },
                },
            ],
        }],
    };
    assert_eq!(read(text), expected);
}

#[test]
fn what_is_not_given_is_its_default() {
    let mut text = "format = 1\n\n[[test]]\nname = \"defaults\"\n".to_owned();
    for name in EventName::ALL {
        text = format!("{text}\n[[test.step]]\nsend = \"{}\"\n", name.as_str());
    }
    text.push_str("\n[[test]]\nname = \"no steps\"\n");
    let file = read(&text);
    let steps: Vec<Step> = EventName::ALL
        .iter()
        .map(|name| Step {
            inputs: Inputs::defaults(*name),
            expect: Expectation::default(),
        })
        .collect();
    assert_eq!(
        file.tests,
        [
            Trial {
                name: "defaults".to_owned(),
                steps,
                ..Trial::default()
            },
            Trial {
                name: "no steps".to_owned(),
                ..Trial::default()
            },
        ]
    );
    let pages = read(
        "format = 1\n[[test]]\nname = \"p\"\n[[test.step]]\nsend = \"content.resolved\"\nkind = \"page\"\n\
         [[test.step]]\nsend = \"content.resolved\"\nkind = \"post\"\n",
    );
    let kinds: Vec<&Inputs> = pages.tests[0]
        .steps
        .iter()
        .map(|step| &step.inputs)
        .collect();
    assert_eq!(
        kinds,
        [
            &Inputs::Content {
                kind: ContentKind::Page,
                address: "/".to_owned()
            },
            &Inputs::Content {
                kind: ContentKind::Post,
                address: "/".to_owned()
            },
        ]
    );
}

#[test]
fn each_refusal_has_its_line_and_column() {
    let file = |test: &str| format!("format = 1\n[[test]]\nname = \"t\"\n{test}");
    let cases: &[(&str, &str)] = &[
        // Line 4 is the first after the name.
        (
            "color = 1\n",
            "4:1: `color` is not a key of a test; its keys are `name`, `grants`, `start`, and `step`",
        ),
        (
            "[[test.step]]\nsend = \"request.received\"\nstatus = 200\n",
            "6:1: `status` is not a key of a `request.received` step; its keys are `send`, `expect`, `method`, `path`, `query`, and `headers`",
        ),
        (
            "[[test.step]]\nsend = \"request.received\"\npath = 5\n",
            "6:8: `path` must be a string, not an integer",
        ),
        (
            "[[test.step]]\nsend = \"request.sent\"\n",
            "5:8: `send` cannot be `request.sent`; it is one of `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, and `system.stopping`",
        ),
        (
            "grants = [\"network\"]\n",
            "4:11: a grant cannot be `network`; it is one of `log`, and `observe-requests`",
        ),
        (
            "[[test.step]]\nsend = \"response.sent\"\nbytes = -1\ncomplete = \"yes\"\n",
            "6:9: `bytes` must be at least 0, not -1",
        ),
        (
            "[[test.step]]\nsend = \"response.answering\"\nstatus = 99\n",
            "6:10: `status` must be from 100 to 599, not 99",
        ),
        (
            "[[test.step]]\nsend = \"system.started\"\ncommit = \"abc\"\n",
            "6:10: `commit` must be a full commit id of 40 hexadecimal digits, not `abc`",
        ),
        (
            "[[test.step]]\nsend = \"content.resolved\"\nkind = \"Big Kind\"\n",
            "6:8: `kind` must be `post`, `page`, or a content type's slug, not `Big Kind`",
        ),
        (
            "[[test.step]]\nmethod = \"GET\"\n",
            "4:1: a step must name the event it sends with `send`",
        ),
        (
            "[[test.step]]\nsend = 1\n",
            "5:8: `send` must be a string, not an integer",
        ),
        (
            "[[test.step]]\nsend = \"content.resolved\"\nkind = 1\n",
            "6:8: `kind` must be a string, not an integer",
        ),
        (
            "[[test.step]]\nsend = \"system.stopping\"\ncommit = 1\n",
            "6:10: `commit` must be a string, not an integer",
        ),
        (
            "name2 = 1\nstart = 3\n",
            "4:1: `name2` is not a key of a test; its keys are `name`, `grants`, `start`, and `step`",
        ),
    ];
    for (test, expected) in cases {
        let problems = refused(&file(test), &hello());
        assert_eq!(
            problems.first().map(String::as_str),
            Some(*expected),
            "{test}"
        );
    }
    let refused_with = |text: &str| refused(text, &hello());
    assert_eq!(
        refused_with("format = 2\n[[test]]\nname = \"a\"\n"),
        ["1:10: `format` must be from 1 to 1, not 2"]
    );
    assert_eq!(
        refused_with("[[test]]\nname = \"a\"\n"),
        ["1:1: the file must say `format = 1`"]
    );
    assert_eq!(
        refused_with("format = 1\n"),
        ["1:1: the file has no tests; add one with `[[test]]`"]
    );
    assert_eq!(
        refused_with("format = 1\n[[test]]\nname = \"a\"\n[[test]]\nname = \"a\"\n"),
        ["4:1: two tests are named `a`"]
    );
    assert_eq!(
        refused_with("format = 1\nname = 1\ntest = 1\n"),
        [
            "2:1: `name` is not a key of the file; its keys are `format`, and `test`",
            "3:8: `test` must be an array, not an integer",
        ]
    );
    assert_eq!(
        refused_with("format = 1\ntest = [1]\n"),
        [
            "2:9: a test must be a table, not an integer",
            "2:9: a test must have a `name`"
        ]
    );
    assert_eq!(
        refused_with("format = 1\n[[test]]\nname = \" \"\n"),
        ["3:8: `name` must not be empty"]
    );
    assert_eq!(
        refused_with("format = 1\n[[test]]\n"),
        ["2:1: a test must have a `name`"]
    );
    assert_eq!(refused_with("format = 1\n[[test]\n").len(), 1);
}

#[test]
fn a_grant_must_be_one_the_manifest_requests() {
    let text = "format = 1\n[[test]]\nname = \"t\"\ngrants = [\"observe-requests\"]\n";
    assert_eq!(
        refused(
            text,
            &manifest(
                "system.started",
                "[capabilities.log]\nneed = \"required\"\n"
            )
        ),
        [
            "4:11: the manifest does not request `observe-requests`, so it cannot be granted; it requests `log`"
        ]
    );
    assert_eq!(
        refused(text, &manifest("system.started", "")),
        [
            "4:11: the manifest does not request `observe-requests`, so it cannot be granted; it requests nothing"
        ]
    );
    let not_array = "format = 1\n[[test]]\nname = \"t\"\ngrants = \"log\"\n";
    assert_eq!(
        refused(not_array, &hello()),
        ["4:10: `grants` must be an array, not a string"]
    );
}

#[test]
fn every_kind_of_refusal_is_reported_together_in_order() {
    let text = r#"format = 1
[[test]]
name = "a"
grants = ["root"]
start = { outcome = "fine", fault = 1, lines = [{ level = "loud" }, { text = "x" }, 3] }

[[test.step]]
send = "system.started"
path = "/"
expect.outcome = "completed"
expect.fault = "boom"
expect.lines-left-out = "many"
expect.denied = { log = 1, root = 2 }
expect.out-of-phase = { "log.write" = -1, "net.open" = 1 }
expect.wish = true

[[test.step]]
send = "response.answering"
headers = { accept = 1 }
expect = 5

[[test]]
name = "a"
step = 2
"#;
    let problems = refused(text, &hello());
    let expected = [
        "4:11: a grant cannot be `root`; it is one of `log`, and `observe-requests`",
        "5:21: `outcome` cannot be `fine`; it is one of `completed`, `fault`, `out-of-work`, `out-of-time`, `over-budget`, `busy`, `not-loaded`, `not-subscribed`, and `quarantined`",
        "5:37: `fault` must be a string, not an integer",
        "5:49: a line must have a `text`",
        "5:59: `level` cannot be `loud`; it is one of `debug`, `info`, `warning`, and `error`",
        "5:69: a line must have a `level`",
        "5:85: a line must be a table, not an integer",
        "5:85: a line must have a `level`",
        "5:85: a line must have a `text`",
        "9:1: `path` is not a key of a `system.started` step; its keys are `send`, `expect`, and `commit`",
        "11:16: `fault` is only for `outcome = \"fault\"`",
        "12:25: `lines-left-out` must be an integer, not a string",
        "13:28: `root` is not a key of `denied`; its keys are `log`, and `observe-requests`",
        "14:39: `log.write` must be at least 0, not -1",
        "14:43: `net.open` is not a key of `out-of-phase`; its keys are `log.write`, and `events.read`",
        "15:8: `wish` is not a key of `expect`; its keys are `outcome`, `fault`, `lines`, `lines-left-out`, `denied`, and `out-of-phase`",
        "19:22: the header `accept` must be a string, not an integer",
        "20:10: `expect` must be a table, not an integer",
        "22:1: two tests are named `a`",
        "24:8: `step` must be an array, not an integer",
    ];
    assert_eq!(problems, expected);
}

#[test]
fn a_problem_shows_its_position_and_message() {
    let problem = TestFileProblem {
        position: Position::new(3, 7),
        message: "wrong".to_owned(),
    };
    assert_eq!(problem.to_string(), "3:7: wrong");
}
