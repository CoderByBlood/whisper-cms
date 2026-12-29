//! Test files of plugins: every key with its default, and every refusal with its line and column
//! (specs/024-extension-sdk/contracts/test-file.md).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "a test fails by panicking, and the whole file is one value"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use adapter_config::{TestFileProblem, TomlFiles, WrittenProposal, test_file};
use application::configuration::Position;
use application::extensions::parse_manifest;
use domain::address::Address;
use domain::configuration::BaseAddress;
use domain::content::{ContentChange, ContentKind, TypeSlug};
use domain::discovery::NotAdded;
use domain::extension::trial::{
    ComponentUse, EndpointSent, Expectation, ExpectedAnswer, ExpectedReply, ExpectedSitemap, Get,
    GivenSettings, Inputs, Level, Line, MadeUpAnswer, MadeUpSecret, Outcome, Sent, SignedBy, Step,
    TestFile, Trial,
};
use domain::extension::{Capability, EventName, HostCall, Manifest};
use domain::feed::FeedFormat;
use domain::plugin_event::{Emission, EmitRefusal, PluginEvent};
use domain::policy::ExtensionId;
use domain::proof::SecretLabel;
use domain::proposal::{Decision, Proposal, ProposalRefusal, ProposalRules, ScriptSources};
use domain::repository::CommitId;
use domain::service::{CallFailure, CallRefusal, ServiceAnswer, ServiceHost, ServiceMethod};
use domain::setting::Settings;
use domain::template::{Decimal, Value as Shown};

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

/// What a site that cannot be read, `none`, and one that permits all HTML make of a proposal.
fn checked(written: &WrittenProposal<'_>) -> Option<Result<Proposal, ProposalRefusal>> {
    (written.site != "none").then(|| {
        let base = BaseAddress::parse("https://example.org/").unwrap();
        let rules = ProposalRules {
            base: &base,
            path: written.path,
            made: written.made,
        };
        Proposal::of_a_test(written.json, &rules, |html| Some(html.to_owned()))
    })
}

/// The files beside a test file: one that is there, and its path.
fn load(path: &str) -> Result<Vec<u8>, String> {
    if path == "messages/paid.bin" {
        Ok(vec![0xff, 0])
    } else {
        Err("it is not there".to_owned())
    }
}

fn read(text: &str) -> TestFile {
    match test_file(text, &hello(), load, checked) {
        Ok(file) => file,
        Err(problems) => panic!("refused: {problems:?}"),
    }
}

/// The problems of `text` as `line:column: message`.
fn refused(text: &str, manifest: &Manifest) -> Vec<String> {
    match test_file(text, manifest, load, checked) {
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
feed = "rss"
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
feed = "atom"
headers = { content-type = "text/html" }
expect = { outcome = "over-budget" }

[[test.step]]
send = "response.sent"
status = 500
feed = "rss"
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

[[test.step]]
send = "content.changed"
changes = [
  { change = "published", kind = "post", address = "/2026/caf%C3%A9/" },
  { change = "changed", kind = "page", address = "/about", former = "/about-us/" },
  { change = "changed", kind = "page", address = "/" },
  { change = "removed", kind = "recipes", address = "/recipes/a/" },
]
"#;
    let at = |path: &str| {
        let segments = path.split('/').filter(|segment| !segment.is_empty());
        Address::new(segments).unwrap()
    };
    let recipes = ContentKind::Custom(TypeSlug::new("recipes").unwrap());
    let changes = vec![
        ContentChange::published(ContentKind::Post, at("2026/café")),
        ContentChange::changed(ContentKind::Page, at("about"), at("about-us")),
        ContentChange::changed(ContentKind::Page, at(""), at("")),
        ContentChange::removed(recipes, at("recipes/a")),
    ];
    let commit = CommitId::parse("0123456789abcdef0123456789abcdef01234567").unwrap();
    let headers = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    let expected = TestFile {
        site: None,
        tests: vec![Trial {
            component: None,
            name: "everything".to_owned(),
            moment: None,
            kept_out: false,
            secrets: BTreeMap::new(),
            scripts: None,
            settings: GivenSettings::default(),
            refused_settings: BTreeSet::new(),
            grants: Some([Capability::Log, Capability::ObserveRequests].into()),
            start: Some(Expectation {
                outcome: Some(Outcome::Completed),
                lines: Some(vec![line(Level::Debug, "ready")]),
                ..Expectation::default()
            }),
            steps: vec![
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Request {
                        feed: Some(FeedFormat::Rss),
                        method: "POST".to_owned(),
                        path: "/hello".to_owned(),
                        query: Some("a=1".to_owned()),
                        headers: headers(&[("cookie", "x"), ("user-agent", "test")]),
                    }),
                    expect: Expectation {
                        outcome: Some(Outcome::Fault),
                        fault: Some("boom".to_owned()),
                        lines: Some(vec![line(Level::Info, "/hello"), line(Level::Warning, "w")]),
                        lines_left_out: Some(2),
                        denied: Some([(Capability::Log, 1)].into()),
                        out_of_phase: Some(
                            [(HostCall::LogWrite, 1), (HostCall::EventsRead, 3)].into(),
                        ),
                        ..Expectation::default()
                    },
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Content {
                        kind: ContentKind::Custom(TypeSlug::new("gallery").unwrap()),
                        address: "/g/1/".to_owned(),
                    }),
                    expect: Expectation::default(),
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Answering {
                        feed: Some(FeedFormat::Atom),
                        status: 404,
                        headers: headers(&[("content-type", "text/html")]),
                    }),
                    expect: Expectation {
                        outcome: Some(Outcome::OverBudget),
                        ..Expectation::default()
                    },
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Sent {
                        feed: Some(FeedFormat::Rss),
                        status: 500,
                        bytes: 12,
                        complete: false,
                        milliseconds: 3,
                    }),
                    expect: Expectation::default(),
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Started {
                        commit: commit.clone(),
                    }),
                    expect: Expectation::default(),
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Stopping { commit }),
                    expect: Expectation {
                        outcome: Some(Outcome::NotSubscribed),
                        ..Expectation::default()
                    },
                },
                Step {
                    shows: None,
                    services: Vec::new(),
                    sent: Sent::Event(Inputs::Changed { changes }),
                    expect: Expectation::default(),
                },
            ],
        }],
    };
    assert_eq!(read(text), expected);
}

#[test]
fn what_is_not_given_is_its_default() {
    let mut text = "format = 1\n\n[[test]]\nname = \"defaults\"\n".to_owned();
    for name in EventName::SENT {
        text = format!("{text}\n[[test.step]]\nsend = \"{}\"\n", name.as_str());
    }
    text.push_str("\n[[test]]\nname = \"no steps\"\n");
    let file = read(&text);
    let steps: Vec<Step> = EventName::SENT
        .iter()
        .map(|name| Step {
            shows: None,
            services: Vec::new(),
            sent: Sent::Event(Inputs::defaults(*name)),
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
        .filter_map(|step| match &step.sent {
            Sent::Event(inputs) => Some(inputs),
            _ => None,
        })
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

/// specs/039-live-content-updates contracts/sdk.md.
#[test]
fn each_change_that_is_not_one_has_its_line_and_column() {
    let changes = |changes: &str| {
        let step = "[[test.step]]\nsend = \"content.changed\"\n";
        let text = format!("format = 1\n[[test]]\nname = \"t\"\n{step}changes = {changes}\n");
        refused(&text, &hello())
    };
    let good = "{ change = \"removed\", kind = \"post\", address = \"/a/\" }";
    let many = format!("[{}]", vec![good; 51].join(","));
    let cases: &[(&str, &[&str])] = &[
        ("1", &["6:11: `changes` must be an array, not an integer"]),
        ("[]", &["6:11: `changes` must have 1 to 50 changes"]),
        (&many, &["6:11: `changes` must have 1 to 50 changes"]),
        (
            "[1]",
            &[
                "6:12: a change must be a table, not an integer",
                "6:12: a change must have `change`",
                "6:12: a change must have `kind`",
                "6:12: a change must have `address`",
            ],
        ),
        (
            "[{ change = 1, kind = \"post\", address = \"/\" }]",
            &["6:23: `change` must be a string, not an integer"],
        ),
        (
            "[{ change = \"moved\", kind = \"post\", address = \"/\", color = 1 }]",
            &[
                "6:23: `change` must be `published`, `changed`, or `removed`, not `moved`",
                "6:62: `color` is not a key of a change; its keys are `change`, `kind`, `address`, and `former`",
            ],
        ),
        (
            "[{ change = \"removed\", kind = \"post\", address = \"/\", former = \"/a/\" }]",
            &["6:73: only a change that is `changed` has a `former` address"],
        ),
        (
            "[{ change = \"changed\", kind = \"A b\", address = \"a\", former = 1 }]",
            &[
                "6:41: `kind` must be `post`, `page`, or a content type's slug, not `A b`",
                "6:58: `address` must be a path that begins with `/`, not `a`",
                "6:72: `former` must be a string, not an integer",
            ],
        ),
    ];
    for (given, expected) in cases {
        assert_eq!(changes(given), *expected, "{given}");
    }
}

#[test]
fn each_refusal_has_its_line_and_column() {
    let file = |test: &str| format!("format = 1\n[[test]]\nname = \"t\"\n{test}");
    let cases: &[(&str, &str)] = &[
        // Line 4 is the first after the name.
        (
            "color = 1\n",
            "4:1: `color` is not a key of a test; its keys are `name`, `moment`, `kept_out`, `secrets`, `grants`, `scripts`, `settings`, `refused_settings`, `start`, `step`, and `component`",
        ),
        (
            "[[test.step]]\nsend = \"request.received\"\nstatus = 200\n",
            "6:1: `status` is not a key of a `request.received` step; its keys are `send`, `services`, `expect`, `method`, `path`, `query`, `feed`, and `headers`",
        ),
        (
            "[[test.step]]\nsend = \"request.received\"\npath = 5\n",
            "6:8: `path` must be a string, not an integer",
        ),
        (
            "[[test.step]]\nsend = \"request.sent\"\n",
            "5:8: `send` cannot be `request.sent`; it is one of `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping`, and `content.changed`",
        ),
        (
            "grants = [\"network\"]\n",
            "4:11: a grant cannot be `network`; it is one of `add-scripts`, `call-services`, `emit-events`, `follow-content`, `guide-crawlers`, `log`, `observe-requests`, `propose-responses`, `read-content`, `read-settings`, `serve-endpoints`, `serve-media`, and `wait-for-services`",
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
            "[[test.step]]\nsend = \"response.sent\"\nfeed = \"json\"\n",
            "6:8: `feed` must be `rss` or `atom`, not `json`",
        ),
        (
            "[[test.step]]\nsend = \"response.sent\"\nfeed = 1\n",
            "6:8: `feed` must be a string, not an integer",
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
            "4:1: a step must name the event it sends with `send`, the address that a theme answers with `get`, or that of an endpoint with `call`, or say `sitemap = true` or `robots = true`",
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
            "4:1: `name2` is not a key of a test; its keys are `name`, `moment`, `kept_out`, `secrets`, `grants`, `scripts`, `settings`, `refused_settings`, `start`, `step`, and `component`",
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
            "2:1: `name` is not a key of the file; its keys are `format`, `site`, `settings`, and `test`",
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
        "4:11: a grant cannot be `root`; it is one of `add-scripts`, `call-services`, `emit-events`, `follow-content`, `guide-crawlers`, `log`, `observe-requests`, `propose-responses`, `read-content`, `read-settings`, `serve-endpoints`, `serve-media`, and `wait-for-services`",
        "5:21: `outcome` cannot be `fine`; it is one of `completed`, `fault`, `out-of-work`, `out-of-time`, `overdue`, `over-budget`, `bad-answer`, `busy`, `used-up`, `not-loaded`, `not-subscribed`, `quarantined`, `not-called`, `no-secret`, `too-large`, and `unproven`",
        "5:37: `fault` must be a string, not an integer",
        "5:49: a line must have a `text`",
        "5:59: `level` cannot be `loud`; it is one of `debug`, `info`, `warning`, and `error`",
        "5:69: a line must have a `level`",
        "5:85: a line must be a table, not an integer",
        "5:85: a line must have a `level`",
        "5:85: a line must have a `text`",
        "9:1: `path` is not a key of a `system.started` step; its keys are `send`, `services`, `expect`, and `commit`",
        "11:16: `fault` is only for `outcome = \"fault\"` and `outcome = \"bad-answer\"`",
        "12:25: `lines-left-out` must be an integer, not a string",
        "13:28: `root` is not a key of `denied`; its keys are `add-scripts`, `call-services`, `emit-events`, `follow-content`, `guide-crawlers`, `log`, `observe-requests`, `propose-responses`, `read-content`, `read-settings`, `serve-endpoints`, `serve-media`, and `wait-for-services`",
        "14:39: `log.write` must be at least 0, not -1",
        "14:43: `net.open` is not a key of `out-of-phase`; its keys are `log.write`, `settings.read`, `events.read`, `theme.request`, `theme.found`, `theme.asset`, `theme.answer`, `content.find`, `content.read`, `response.propose`, `script.propose`, `plugin-events.emit`, `endpoint.request`, `endpoint.message`, `endpoint.answer`, `services.call`, `services.outcome`, `services.content`, `services-wait.wait`, and `sitemap.answer`",
        "15:8: `wish` is not a key of `expect`; its keys are `outcome`, `fault`, `lines`, `lines-left-out`, `denied`, `out-of-phase`, `proposals`, `refused`, `emitted`, `not_emitted`, and `refused_calls`",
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

/// A theme that may read content.
fn plain() -> Manifest {
    let text = "schema = 1\nid = \"acme/plain\"\nversion = \"1.0.0\"\nkind = \"theme\"\n\
                host_interface = \"^0.3\"\nroutes = [\"GET fallback\"]\n\
                [capabilities.read-content]\nneed = \"required\"\n";
    parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*.
#[test]
fn a_test_of_a_theme_says_whether_search_engines_are_kept_out() {
    let text = |value: &str| format!("format = 1\n[[test]]\nname = \"t\"\nkept_out = {value}\n");
    for value in [true, false] {
        let file = test_file(&text(&value.to_string()), &plain(), load, checked).unwrap();
        assert_eq!(file.tests[0].kept_out, value);
    }
    assert_eq!(
        refused(&text("\"yes\""), &plain()),
        ["4:12: `kept_out` must be a boolean, not a string"]
    );
    assert_eq!(
        refused(&text("true"), &hello()),
        ["4:12: `kept_out` is for tests of themes: a plugin is not told of it"]
    );
}

/// specs/025-theme-runtime/contracts/test-file.md.
#[test]
fn a_theme_is_asked_for_addresses_of_a_site() {
    let text = r#"format = 1
site = "../site"

[[test]]
name = "a page"
moment = 2026-12-21T09:00:00Z

[[test.step]]
get = "/recipes/soup/?big=1"
headers = { Cookie = "theme=dark" }

[test.step.expect]
outcome = "completed"
route = "GET item:recipes"
status = 200
template = "recipe"
theme = "acme/plain"
tried = ["single-recipes-soup", "recipe"]
headers = { Cache-Control = "no-cache" }
page = ["<h1>Soup</h1>"]
page-without = ["Draft"]
redirect = "/new/"
built_in = false
entries = ["/recipes/soup/"]

[test.step.expect.context]
"item.title" = "Soup"
"item.fields.servings" = 4
"item.fields.rating" = 4.5
"item.fields.vegan" = true
"#;
    let headers = |name: &str, value: &str| [(name.to_owned(), value.to_owned())].into();
    let context = [
        ("item.title", Shown::text("Soup")),
        ("item.fields.servings", Shown::Integer(4)),
        (
            "item.fields.rating",
            Shown::Decimal(Decimal::new(4.5).unwrap()),
        ),
        ("item.fields.vegan", Shown::Bool(true)),
    ];
    let expected = TestFile {
        site: Some("../site".to_owned()),
        tests: vec![Trial {
            name: "a page".to_owned(),
            moment: Some("2026-12-21T09:00:00Z".parse().unwrap()),
            steps: vec![Step {
                shows: None,
                services: Vec::new(),
                sent: Sent::Get(Get {
                    address: "/recipes/soup/?big=1".to_owned(),
                    headers: headers("cookie", "theme=dark"),
                    proposals: Vec::new(),
                }),
                expect: Expectation {
                    outcome: Some(Outcome::Completed),
                    answer: ExpectedAnswer {
                        route: Some("GET item:recipes".to_owned()),
                        status: Some(200),
                        template: Some("recipe".to_owned()),
                        theme: Some("acme/plain".to_owned()),
                        tried: Some(vec!["single-recipes-soup".to_owned(), "recipe".to_owned()]),
                        headers: headers("cache-control", "no-cache"),
                        context: context.map(|(path, value)| (path.to_owned(), value)).into(),
                        page: vec!["<h1>Soup</h1>".to_owned()],
                        page_without: vec!["Draft".to_owned()],
                        redirect: Some("/new/".to_owned()),
                        built_in: Some(false),
                        entries: Some(vec!["/recipes/soup/".to_owned()]),
                    },
                    ..Expectation::default()
                },
            }],
            ..Trial::default()
        }],
    };
    assert_eq!(test_file(text, &plain(), load, checked), Ok(expected));
}

#[test]
fn what_a_theme_is_asked_is_refused_at_its_place() {
    let file = |step: &str| {
        format!(
            "format = 1\nsite = \"s\"\n[[test]]\nname = \"t\"\nmoment = 2026-12-21T09:00:00Z\n\
             [[test.step]]\n{step}\n"
        )
    };
    let cases = [
        (
            "get = \"about\"",
            "7:7: `get` must be a path that begins with `/`, not `about`",
        ),
        ("get = 1", "7:7: `get` must be a string, not an integer"),
        (
            "get = \"/\"\nsend = \"request.received\"",
            "8:1: `send` is not a key of a `get` step; its keys are `get`, `headers`, `proposals`, and `expect`",
        ),
        (
            "get = \"/\"\nexpect.status = 99",
            "8:17: `status` must be from 100 to 599, not 99",
        ),
        (
            "get = \"/\"\nexpect.built_in = 1",
            "8:19: `built_in` must be a boolean, not an integer",
        ),
        (
            "get = \"/\"\nexpect.page = \"x\"",
            "8:15: `page` must be an array, not a string",
        ),
        (
            "get = \"/\"\nexpect.page = [1]",
            "8:16: a text of `page` must be a string, not an integer",
        ),
        (
            "get = \"/\"\nexpect.context = { item = [1] }",
            "8:27: `item` must be a string, a number, or a boolean, not an array; name a part of it, such as `\"item.title\"`",
        ),
        (
            "get = \"/\"\nexpect.context = { item = nan }",
            "8:27: `item` must be a string, a number, or a boolean, not a floating-point number; name a part of it, such as `\"item.title\"`",
        ),
        (
            "send = \"request.received\"",
            "7:8: a theme handles no events; ask for an address with `get`",
        ),
    ];
    for (step, expected) in cases {
        let problems = refused(&file(step), &plain());
        assert_eq!(
            problems.first().map(String::as_str),
            Some(expected),
            "{step}"
        );
    }
    let sends = "format = 1\n[[test]]\nname = \"t\"\n[[test.step]]\nsend = \"request.received\"\n\
                 expect.route = \"post\"\n";
    assert_eq!(
        refused(sends, &hello()),
        [
            "6:8: `route` is not a key of `expect`; its keys are `outcome`, `fault`, `lines`, `lines-left-out`, `denied`, `out-of-phase`, `proposals`, `refused`, `emitted`, `not_emitted`, and `refused_calls`",
        ]
    );
    let asks = "[[test]]\nname = \"t\"\n[[test.step]]\nget = \"/\"\n";
    assert_eq!(
        refused(&format!("format = 1\n{asks}"), &plain()),
        [
            "1:1: a file with a `get` step must name the folder of its site with `site`",
            "2:1: a test with a `get` step must say when it is asked with `moment`, such as `moment = 2026-12-21T09:00:00Z`",
        ]
    );
    let test = "[[test]]\nname = \"t\"\n";
    assert_eq!(
        refused(&format!("format = 1\nsite = 5\n{test}"), &plain()),
        ["2:8: `site` must be a string, not an integer"]
    );
    assert_eq!(
        refused(
            &format!("format = 1\nsite = \" \"\n{test}moment = 2026-12-21\n"),
            &plain()
        ),
        [
            "2:8: `site` must not be empty",
            "5:10: `moment` must be a date and a time in UTC, such as 2026-12-21T09:00:00Z",
        ]
    );
    assert_eq!(
        refused(
            &format!("format = 1\nsite = \"s\"\n{test}moment = 5\n"),
            &plain()
        ),
        ["5:10: `moment` must be a date and a time in UTC, such as 2026-12-21T09:00:00Z",]
    );
    assert_eq!(
        refused(
            &format!("format = 1\nsite = \"s\"\n{test}[[test.step]]\nget = \"/\"\n"),
            &hello()
        ),
        [
            "3:1: a test with a `get` step must say when it is asked with `moment`, such as `moment = 2026-12-21T09:00:00Z`",
            "6:7: only a theme answers addresses; send an event with `send`",
        ]
    );
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*.
#[test]
fn a_plugin_reads_a_site() {
    let head = "format = 1\nsite = \"s\"\n[[test]]\nname = \"t\"\n";
    let timed = format!("{head}moment = 2026-12-21T09:00:00Z\n[[test.step]]\n");
    let read = |step: &str| test_file(&format!("{timed}{step}"), &adds(), load, checked);
    let file = read("send = \"content.resolved\"\nshows = \"/soup/\"\n").unwrap();
    assert_eq!(file.site.as_deref(), Some("s"));
    assert_eq!(file.tests[0].steps[0].shows.as_deref(), Some("/soup/"));
    let answering = read("send = \"response.answering\"\nshows = \"/soup/\"\n").unwrap();
    assert!(answering.tests[0].steps[0].shows.is_some());
    // What it proposes is as the host of that site has it.
    let proposing = |event: &str, json: &str| {
        let step = format!("send = \"{event}\"\nexpect.proposals = [{json}]\n");
        read(&step).map(|mut file| file.tests.remove(0).steps.remove(0).expect.proposals)
    };
    let gone = proposing("content.resolved", "{ status = 410 }").unwrap();
    assert_eq!(gone.map(|all| all.len()), Some(1));
    let late = proposing("response.answering", "{ status = 410 }").unwrap_err();
    assert!(
        late[0].message.contains("refused as `too-late`"),
        "{late:?}"
    );
    // That its site cannot be read, the run tells.
    let unread = timed.replace("\"s\"", "\"none\"");
    let step = "send = \"content.resolved\"\nexpect.proposals = [{ status = 410 }]\n";
    let unread = test_file(&format!("{unread}{step}"), &adds(), load, checked).unwrap();
    assert_eq!(unread.tests[0].steps[0].expect.proposals, Some(Vec::new()));

    let wrong = [
        (format!("{head}[[test.step]]\nsend = \"content.resolved\"\n"), "3:1: a test with a `site` must say when it is asked with `moment`, such as `moment = 2026-12-21T09:00:00Z`"),
        (format!("{timed}send = \"content.resolved\"\nshows = \"soup\"\n"), "8:9: `shows` must be the address of an item that begins with `/`, not `soup`"),
        (format!("{timed}send = \"content.resolved\"\nshows = 5\n"), "8:9: `shows` must be a string, not an integer"),
        (format!("{timed}send = \"response.sent\"\nshows = \"/soup/\"\n"), "8:1: `shows` is not a key of a `response.sent` step; its keys are `send`, `services`, `expect`, `status`, `feed`, `bytes`, `complete`, and `milliseconds`"),
        ("format = 1\n[[test]]\nname = \"t\"\n[[test.step]]\nsend = \"content.resolved\"\nshows = \"/\"\n".to_owned(), "6:9: a file with `shows` must name the folder of its site with `site`"),
    ];
    for (text, expected) in wrong {
        assert_eq!(refused(&text, &adds())[0], expected);
    }
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*: the same for a plugin and a theme.
#[test]
fn a_step_writes_the_sitemap() {
    let head = "format = 1\nsite = \"s\"\n[[test]]\nname = \"t\"\n";
    let timed = format!("{head}moment = 2026-12-21T09:00:00Z\n[[test.step]]\n");
    let addresses = |all: &[&str]| Some(all.iter().map(|one| (*one).to_owned()).collect());
    for manifest in [hello(), plain()] {
        let read = |step: &str| {
            let file = test_file(&format!("{timed}{step}"), &manifest, load, checked);
            file.unwrap().tests.remove(0).steps.remove(0)
        };
        let bare = read("sitemap = true\n");
        assert_eq!(bare.sent, Sent::Sitemap);
        assert_eq!(bare.expect, Expectation::default());
        let full = read(
            "sitemap = true\nexpect.outcome = \"completed\"\nexpect.adds = [\"/shop/\"]\n\
             expect.leaves_out = []\nexpect.not_added = { nothing = 1, too-many = 2 }\n",
        );
        assert_eq!(full.expect.outcome, Some(Outcome::Completed));
        let expected = ExpectedSitemap {
            adds: addresses(&["/shop/"]),
            leaves_out: addresses(&[]),
            not_added: Some([(NotAdded::Nothing, 1), (NotAdded::TooMany, 2)].into()),
        };
        assert_eq!(full.expect.sitemap, expected);
    }
    let keys = "`outcome`, `fault`, `lines`, `lines-left-out`, `denied`, `out-of-phase`, `adds`, \
                `leaves_out`, and `not_added`";
    let reasons = "`no-address`, `too-long`, `nothing`, `own`, `unfit`, `twice`, and `too-many`";
    let step = |step: &str| format!("{timed}sitemap = true\n{step}\n");
    let wrong = [
        (format!("{timed}sitemap = false\n"), "7:11: `sitemap` must be `true`".to_owned()),
        (format!("{timed}sitemap = 1\n"), "7:11: `sitemap` must be a boolean, not an integer".to_owned()),
        (step("send = \"request.received\""), "8:1: `send` is not a key of a `sitemap` step; its keys are `sitemap`, and `expect`".to_owned()),
        (step("expect.status = 200"), format!("8:8: `status` is not a key of `expect`; its keys are {keys}")),
        (step("expect.adds = [\"shop\"]"), "8:16: an address of `adds` must begin with `/`, not `shop`".to_owned()),
        (step("expect.leaves_out = [1]"), "8:22: an address of `leaves_out` must be a string, not an integer".to_owned()),
        (step("expect.not_added = { bad = 1 }"), format!("8:22: `bad` is not a key of `not_added`; its keys are {reasons}")),
        (format!("{head}[[test.step]]\nsitemap = true\n"), "3:1: a test with a `sitemap` step must say when it is asked with `moment`, such as `moment = 2026-12-21T09:00:00Z`".to_owned()),
        ("format = 1\n[[test]]\nname = \"t\"\nmoment = 2026-12-21T09:00:00Z\n[[test.step]]\nsitemap = true\n".to_owned(), "1:1: a file with a `sitemap` step must name the folder of its site with `site`".to_owned()),
    ];
    for (text, expected) in wrong {
        assert_eq!(refused(&text, &hello()), [expected]);
    }
}

/// specs/038-sitemaps-discovery contracts/sdk.md, *Test files*: it needs neither a site nor a moment.
#[test]
fn a_step_asks_for_robots_txt() {
    let head = "format = 1\n[[test]]\nname = \"t\"\n[[test.step]]\n";
    for manifest in [hello(), plain()] {
        let read = |step: &str| {
            let file = test_file(&format!("{head}{step}"), &manifest, load, checked);
            file.unwrap().tests.remove(0).steps.remove(0)
        };
        let bare = read("robots = true\n");
        assert_eq!(bare.sent, Sent::Robots);
        assert_eq!(bare.expect, Expectation::default());
        let full = read(
            "robots = true\nexpect.outcome = \"completed\"\nexpect.robots = [\"Disallow: /a/\"]\n",
        );
        assert_eq!(full.expect.outcome, Some(Outcome::Completed));
        assert_eq!(full.expect.robots, Some(vec!["Disallow: /a/".to_owned()]));
    }
    for (step, expected) in [
        ("robots = false\n", "5:10: `robots` must be `true`"),
        (
            "robots = 1\n",
            "5:10: `robots` must be a boolean, not an integer",
        ),
        (
            "robots = true\nsend = \"request.received\"\n",
            "6:1: `send` is not a key of a `robots` step; its keys are `robots`, and `expect`",
        ),
        (
            "robots = true\nexpect.adds = []\n",
            "6:8: `adds` is not a key of `expect`; its keys are `outcome`, and `robots`",
        ),
        (
            "robots = true\nexpect.robots = [1]\n",
            "6:18: a line of `robots` must be a string, not an integer",
        ),
    ] {
        assert_eq!(refused(&format!("{head}{step}"), &hello()), [expected]);
    }
}

/// A plugin that may propose everything.
fn adds() -> Manifest {
    manifest(
        "request.received",
        "[capabilities.observe-requests]\nneed = \"required\"\n\
         [capabilities.propose-responses]\nneed = \"required\"\n\
         [capabilities.add-scripts]\nneed = \"required\"\nfrom = [\"https://stats.example/js/\"]\n",
    )
}

fn proposal(json: &str) -> Proposal {
    testkit::fakes::written_proposal(json, "/x/").unwrap()
}

/// specs/026-plugin-response-proposals/contracts/test-file.md.
#[test]
fn the_proposals_of_a_plugin_are_expected() {
    let text = r#"format = 1
[[test]]
name = "adds"
scripts = ["https://stats.example/js/s.js"]
[[test.step]]
send = "content.resolved"
address = "/blog/boats/"
[test.step.expect]
proposals = [
    { insert = "body-end", html = "<p>Closed.</p>" },
    { header = ["x-robots-tag", "noindex"] },
    { redirect = "/new/", permanent = true },
    { insert = "body-end", script = "https://other.example/s.js?v=1", data = { site = "a" } },
    { menu = "primary", at = "end", entry = { label = "Shop", address = "/shop/", below = [{ label = "Boats", address = "/shop/boats/" }] }, when = { path = "/blog/" } },
    { widget = "offers", title = "Offers", html = "<p>Rope</p>", when = { kinds = ["home"] } },
]
refused = { source = 1, too-many = 2 }
"#;
    let file = test_file(text, &adds(), load, checked).unwrap();
    let sources = ScriptSources::new(&["https://stats.example/js/s.js"]).unwrap();
    assert_eq!(file.tests[0].scripts, Some(sources));
    let expected = [
        r#"{"insert":"body-end","html":"<p>Closed.</p>"}"#,
        r#"{"header":["x-robots-tag","noindex"]}"#,
        r#"{"redirect":"/new/","permanent":true}"#,
        r#"{"insert":"body-end","script":"https://other.example/s.js?v=1","data":{"site":"a"}}"#,
        r#"{"menu":"primary","at":"end","entry":{"label":"Shop","address":"/shop/","below":[{"label":"Boats","address":"/shop/boats/"}]},"when":{"path":"/blog/"}}"#,
        r#"{"widget":"offers","title":"Offers","html":"<p>Rope</p>","when":{"kinds":["home"]}}"#,
    ];
    let expect = &file.tests[0].steps[0].expect;
    assert_eq!(expect.proposals, Some(expected.map(proposal).into()));
    let refused = [(ProposalRefusal::TooMany, 2), (ProposalRefusal::Source, 1)];
    assert_eq!(expect.refused, Some(refused.into()));
}

#[test]
fn the_proposals_for_a_page_of_a_theme_are_read() {
    let file = |site: &str| {
        let text = format!(
            "format = 1\nsite = \"{site}\"\n[[test]]\nname = \"t\"\nmoment = 2026-12-21T09:00:00Z\n\
             [[test.step]]\nget = \"/a/?x=1\"\n\
             proposals = [{{ from = \"acme/notice\", status = 410 }}]\n\
             expect = {{ decisions = [\"applied\", \"no-place\"] }}\n"
        );
        test_file(&text, &plain(), load, checked).unwrap()
    };
    let step = file("s").tests[0].steps[0].clone();
    let decisions = vec![Decision::Applied, Decision::NoPlace];
    assert_eq!(step.expect.decisions, Some(decisions));
    let from = ExtensionId::parse("acme/notice").unwrap();
    let gone = proposal(r#"{"status":410}"#);
    let proposals = |step: &Step| match &step.sent {
        Sent::Get(get) => get.proposals.clone(),
        _ => panic!("a theme is sent no event"),
    };
    assert_eq!(proposals(&step), [(from, gone)]);
    // That its site cannot be read, who runs the tests tells.
    assert_eq!(proposals(&file("none").tests[0].steps[0]), []);
}

#[test]
fn a_proposal_that_a_server_refuses_is_refused_at_its_place() {
    let theme = |rest: &str| {
        format!(
            "format = 1\nsite = \"s\"\n[[test]]\nname = \"t\"\nmoment = 2026-12-21T09:00:00Z\n\
             [[test.step]]\nget = \"/a/?x=1\"\n{rest}\n"
        )
    };
    let from = "from = \"acme/notice\"";
    let plugin = |event: &str, rest: &str| {
        format!("format = 1\n[[test]]\nname = \"t\"\n[[test.step]]\nsend = \"{event}\"\n{rest}\n")
    };
    let cases = [
        (
            theme(&format!("proposals = [{{ {from}, status = 200 }}]")),
            "8:14: this proposal would be refused as `status`: a status must be 403, 404, 410, 451, or 503",
        ),
        // The query is no part of the path.
        (
            theme(&format!("proposals = [{{ {from}, redirect = \"/a/\" }}]")),
            "8:14: this proposal would be refused as `address`: a redirect must lead to another address of the site, an address in a feed begins with `/` or `https://`, and one in a menu begins with `/`, `https://`, `http://`, `mailto:`, or `tel:`",
        ),
        (
            theme(&format!(
                "proposals = [{{ {from}, menu = \"primary\", at = \"end\", entry = {{ label = \"\", address = \"/\" }} }}]"
            )),
            "8:14: this proposal would be refused as `value`: one of its values is not permitted",
        ),
        (
            theme("proposals = [{ status = 410 }]"),
            "8:14: a proposal must name the plugin that it is from with `from`, such as `from = \"acme/notice\"`",
        ),
        (
            theme("proposals = [{ from = \"notice\", status = 410 }]"),
            "8:23: `from` must be the name of a plugin, not `notice`",
        ),
        (
            theme("proposals = [{ from = 1, status = 410 }]"),
            "8:23: `from` must be a string, not an integer",
        ),
        (
            theme("proposals = [1]"),
            "8:14: a proposal must be a table, not an integer",
        ),
        (
            theme("expect.decisions = [\"fine\"]"),
            "8:21: a decision cannot be `fine`; it is one of `applied`, `discarded`, `conflict`, `no-place`, `not-here`, `too-large`, and `no-theme`",
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(refused(&text, &plain()), [expected], "{text}");
    }
    let cases = [
        (
            plugin(
                "response.answering",
                "expect.proposals = [{ status = 410 }]",
            ),
            "6:21: this proposal would be refused as `too-late`: a status, a redirect, an entry of a menu, or a widget is possible only before the page is made",
        ),
        (
            plugin(
                "request.received",
                "expect.proposals = [{ status = 4.5, at = 2026-12-21, no = [true, nan] }]",
            ),
            "6:21: this proposal would be refused as `malformed`: it is not written as a proposal is",
        ),
        (
            plugin("request.received", "expect.refused = { fine = 1 }"),
            "6:20: `fine` is not a key of `refused`; its keys are `malformed`, `too-many`, `too-large`, `too-late`, `status`, `address`, `header`, `value`, `place`, `entry`, `markup`, and `source`",
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(refused(&text, &adds()), [expected], "{text}");
    }
}

#[test]
fn the_addresses_of_scripts_are_checked() {
    let file = |scripts: &str| format!("format = 1\n[[test]]\nname = \"t\"\nscripts = {scripts}\n");
    let cases = [
        (
            "[\"https://a.example/\", \"http://b.example/\"]",
            "4:34: `scripts`: must be an `https://` address without a user name, a query, or a fragment, such as `https://stats.example/js/`",
        ),
        (
            "[1]",
            "4:12: an address of `scripts` must be a string, not an integer",
        ),
        // The others are not looked at then.
        (
            "[1, \"http://b.example/\"]",
            "4:12: an address of `scripts` must be a string, not an integer",
        ),
        ("1", "4:11: `scripts` must be an array, not an integer"),
    ];
    for (scripts, expected) in cases {
        assert_eq!(refused(&file(scripts), &adds()), [expected], "{scripts}");
    }
    assert_eq!(
        refused(&file("[]"), &hello()),
        ["4:11: `scripts` is only for a plugin that requests `add-scripts`"]
    );
}

/// A plugin that emits and listens, and may observe requests.
fn shop() -> Manifest {
    let text = "schema = 1\nid = \"acme/hello\"\nversion = \"1.0.0\"\nkind = \"plugin\"\n\
         host_interface = \"^0.3.3\"\nevents = [\"request.received\"]\n\
         [capabilities.observe-requests]\nneed = \"optional\"\n\
         [capabilities.emit-events]\nneed = \"required\"\n\
         [emits.\"cart.filled\"]\nvalues = { product = \"text\", price = \"number?\", sizes = \"integer[]?\" }\n\
         [emits.\"cart.left\"]\n\
         [listens.\"acme/shop:product.viewed\"]\nvalues = { product = \"text\", price = \"number?\" }\n\
         [listens.\"acme/shop:closed\"]\nneed = \"optional\"\n";
    parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

/// A test of [`shop`] with `keys` in the test, and a step with `step` in it.
fn step_of(keys: &str, step: &str) -> String {
    format!("format = 1\n[[test]]\nname = \"t\"\n{keys}\n[[test.step]]\n{step}\n")
}

/// The event of another plugin that is sent, with the host's event during which it comes.
fn told(keys: &str, step: &str) -> (PluginEvent, EventName) {
    let file = test_file(&step_of(keys, step), &shop(), load, checked).unwrap();
    let mut steps = file.tests.iter().flat_map(|test| &test.steps);
    match steps.next().map(|step| &step.sent) {
        Some(Sent::PluginEvent { event, during }) => (event.clone(), *during),
        other => panic!("sent {other:?}"),
    }
}

/// specs/081-plugin-events/contracts/test-file.md.
#[test]
fn an_event_of_another_plugin_is_sent_with_the_values_of_the_subscription() {
    let viewed = "send = \"acme/shop:product.viewed\"\n";
    let (event, during) = told(
        "",
        &format!("{viewed}values = {{ product = \"A-17\", price = 12 }}"),
    );
    assert_eq!(event.name().to_string(), "acme/shop:product.viewed");
    assert_eq!(
        event.data(),
        r#"{"event":"acme/shop:product.viewed","data":{"price":12.0,"product":"A-17"}}"#
    );
    assert_eq!(during, EventName::ContentResolved);
    // Without requests to observe, it comes during an event of the server.
    let (event, during) = told("grants = [\"emit-events\"]", "send = \"acme/shop:closed\"");
    assert_eq!(event.data(), r#"{"event":"acme/shop:closed","data":{}}"#);
    assert_eq!(during, EventName::SystemStarted);
    let observing = "grants = [\"observe-requests\"]";
    let (_, during) = told(observing, "send = \"acme/shop:closed\"");
    assert_eq!(during, EventName::ContentResolved);
    let (_, during) = told(
        "",
        "send = \"acme/shop:closed\"\nduring = \"response.sent\"",
    );
    assert_eq!(during, EventName::ResponseSent);
}

#[test]
fn the_events_that_a_plugin_emits_are_expected() {
    let step = "send = \"request.received\"\n[test.step.expect]\nemitted = [\n\
                { event = \"cart.filled\", values = { product = \"A\", sizes = [1, 2] } },\n\
                { event = \"cart.left\" },\n]\nnot_emitted = { values = 1, too-many = 2 }";
    let file = test_file(&step_of("", step), &shop(), load, checked).unwrap();
    let expect = &file.tests[0].steps[0].expect;
    let emitted: Vec<String> = expect
        .emitted
        .iter()
        .flatten()
        .map(|one: &Emission| one.to_json().to_string())
        .collect();
    assert_eq!(
        emitted,
        [
            r#"{"event":"cart.filled","values":{"product":"A","sizes":[1,2]}}"#,
            r#"{"event":"cart.left","values":{}}"#,
        ]
    );
    let refused = [(EmitRefusal::TooMany, 2), (EmitRefusal::Values, 1)];
    assert_eq!(expect.not_emitted, Some(refused.into()));
}

#[test]
fn an_event_of_plugins_that_does_not_fit_is_refused_at_its_place() {
    let viewed = |rest: &str| format!("send = \"acme/shop:product.viewed\"\n{rest}");
    let emitted = |one: &str| format!("send = \"request.received\"\nexpect.emitted = [{one}]");
    let long = "x".repeat(4 << 10);
    let cases = [
        (
            "send = \"acme/shop:sold\"".to_owned(),
            "6:8: the manifest does not listen to the event `acme/shop:sold`; those that it does are `acme/shop:closed`, and `acme/shop:product.viewed`",
        ),
        (
            "send = \"shop:sold\"".to_owned(),
            "6:8: the manifest does not listen to the event `shop:sold`; those that it does are `acme/shop:closed`, and `acme/shop:product.viewed`",
        ),
        (
            viewed(""),
            "6:8: `product.viewed` must have the value `product`, of the type `text`",
        ),
        (
            viewed("values = { price = 1.5 }"),
            "7:10: `product.viewed` must have the value `product`, of the type `text`",
        ),
        (
            viewed("values = { product = \"A\", price = \"1\" }"),
            "7:35: `price` must be `number`, as in the manifest",
        ),
        (
            viewed("values = { product = \"A\", price = nan }"),
            "7:35: `price` must be `number`, as in the manifest",
        ),
        (
            viewed("values = { product = \"A\", colour = 1 }"),
            "7:27: `colour` is not a value of `product.viewed` in the manifest; its values are `price`, and `product`",
        ),
        (
            viewed("values = { product = \"A\", \"no name\" = 1 }"),
            "7:27: `no name` is not a value of `product.viewed` in the manifest; its values are `price`, and `product`",
        ),
        (
            viewed(&format!("values = {{ product = \"{long}\" }}")),
            "7:10: this event cannot be sent: the data of an event may have at most 16 KiB, and each value 4 KiB",
        ),
        (
            viewed("values = { product = \"A\" }\nduring = \"later\""),
            "8:10: `during` cannot be `later`; it is one of `request.received`, `content.resolved`, `response.answering`, `response.sent`, `system.started`, `system.stopping`, and `content.changed`",
        ),
        (
            viewed("values = { product = \"A\" }\npath = \"/\""),
            "8:1: `path` is not a key of a step with an event of another plugin; its keys are `send`, `values`, `during`, `shows`, `services`, and `expect`",
        ),
        (
            emitted("{ event = \"cart.lost\" }"),
            "7:29: the manifest does not declare the event `cart.lost`; those that it does are `cart.filled`, and `cart.left`",
        ),
        (
            emitted("{ event = \"No\" }"),
            "7:29: the manifest does not declare the event `No`; those that it does are `cart.filled`, and `cart.left`",
        ),
        (
            emitted("{ event = 1 }"),
            "7:29: `event` must be a string, not an integer",
        ),
        (
            emitted("{ event = \"cart.left\", values = { a = 1 } }"),
            "7:53: `a` is not a value of `cart.left` in the manifest; its values are nothing",
        ),
        (
            emitted("{ values = {} }"),
            "7:19: an emitted event must have its name, as in `event = \"product.viewed\"`",
        ),
        (
            "send = \"request.received\"\nexpect.not_emitted = { fine = 1 }".to_owned(),
            "7:24: `fine` is not a key of `not_emitted`; its keys are `malformed`, `too-many`, `too-large`, `not-declared`, and `values`",
        ),
    ];
    for (step, expected) in cases {
        assert_eq!(refused(&step_of("", &step), &shop()), [expected], "{step}");
    }
}

/// A plugin with endpoints: one that anybody may read, and one that needs a proof.
fn orders() -> Manifest {
    let text = "schema = 1\nid = \"acme/shop\"\nversion = \"1.0.0\"\nkind = \"plugin\"\n\
         host_interface = \"^0.3.4\"\n[capabilities.serve-endpoints]\nneed = \"required\"\n\
         [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\
         [endpoints.paid]\nmethod = \"POST\"\npath = \"orders/{order}/paid\"\n\
         proof = { signature = \"stripe\", secret = \"signing\" }\n";
    parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

const MOMENT: &str = "moment = 2026-12-23T10:00:00Z\n";
const SECRETS: &str = "secrets = { signing = \"made up\" }\n";

/// specs/027-plugin-endpoints/contracts/test-file.md.
#[test]
fn an_endpoint_is_called() {
    let step = r#"call = "/orders/17/paid?source=shop"
method = "POST"
headers = { Content-Type = "application/json" }
message = '{"paid":true}'
sign = "signing"
signed_at = 2026-12-23T09:00:00Z
[test.step.expect]
outcome = "completed"
status = 200
type = "application/json"
headers = { Vary = "X-Kind" }
redirect = "/a/"
content = "ok"

[[test.step]]
call = "/events.ics"
message_file = "messages/paid.bin"
expect = { content_file = "messages/paid.bin" }"#;
    let text = step_of(&format!("{MOMENT}{SECRETS}"), step);
    let file = test_file(&text, &orders(), load, checked).unwrap();
    let trial = &file.tests[0];
    let signing = SecretLabel::new("signing").unwrap();
    let secret = MadeUpSecret::new("made up").unwrap();
    assert_eq!(trial.secrets, [(signing.clone(), secret)].into());
    let header = |name: &str, value: &str| [(name.to_owned(), value.to_owned())].into();
    let paid = Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Endpoint(EndpointSent {
            address: "/orders/17/paid?source=shop".to_owned(),
            method: "POST".to_owned(),
            headers: header("content-type", "application/json"),
            message: br#"{"paid":true}"#.to_vec(),
            signed: Some(SignedBy {
                secret: signing,
                at: "2026-12-23T09:00:00Z".parse().ok(),
            }),
        }),
        expect: Expectation {
            outcome: Some(Outcome::Completed),
            reply: ExpectedReply {
                status: Some(200),
                of: Some("application/json".to_owned()),
                headers: header("vary", "X-Kind"),
                redirect: Some("/a/".to_owned()),
                content: Some(b"ok".to_vec()),
            },
            ..Expectation::default()
        },
    };
    let calendar = Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Endpoint(EndpointSent {
            address: "/events.ics".to_owned(),
            method: "GET".to_owned(),
            headers: BTreeMap::new(),
            message: vec![0xff, 0],
            signed: None,
        }),
        expect: Expectation {
            reply: ExpectedReply {
                content: Some(vec![0xff, 0]),
                ..ExpectedReply::default()
            },
            ..Expectation::default()
        },
    };
    assert_eq!(trial.steps, [paid, calendar]);
}

#[test]
fn mistakes_in_a_call_are_refused_at_their_places() {
    let call = "call = \"/orders/1/paid\"";
    let refuse = |keys: &str, step: &str| refused(&step_of(keys, step), &orders());
    let both = format!("{MOMENT}{SECRETS}");
    let cases = [
        ("call = \"orders\"", "8:8: `call` must be a path below the plugin's own address that begins with `/`, not `orders`".to_owned()),
        ("call = 1", "8:8: `call` must be a string, not an integer".to_owned()),
        (&*format!("{call}\nsend = \"x\""), "9:1: `send` is not a key of a `call` step; its keys are `call`, `method`, `headers`, `message`, `message_file`, `sign`, `signed_at`, `services`, and `expect`".to_owned()),
        (&*format!("{call}\nsign = 1"), "9:8: `sign` must be a string, not an integer".to_owned()),
        (&*format!("{call}\nmessage_file = 1"), "9:16: `message_file` must be a string, not an integer".to_owned()),
        (&*format!("{call}\nsign = \"other\""), "9:8: the test gives no secret `other`; add it to the `secrets` of the test".to_owned()),
        (&*format!("{call}\nsigned_at = 2026-12-23T10:00:00Z"), "9:13: `signed_at` is only for a step with `sign`".to_owned()),
        (&*format!("{call}\nsign = \"signing\"\nsigned_at = \"now\""), "10:13: `signed_at` must be a date and a time in UTC, such as 2026-12-21T09:00:00Z".to_owned()),
        (&*format!("{call}\nmessage = \"a\"\nmessage_file = \"b\""), "10:16: a step has either `message` or `message_file`".to_owned()),
        (&*format!("{call}\nmessage_file = \"none\""), "9:16: `message_file` cannot be read: it is not there".to_owned()),
        (&*format!("{call}\nexpect = {{ content_file = \"none\" }}"), "9:27: `content_file` cannot be read: it is not there".to_owned()),
        (&*format!("{call}\nexpect = 1"), "9:10: `expect` must be a table, not an integer".to_owned()),
        (&*format!("{call}\nexpect = {{ route = \"post\" }}"), "9:12: `route` is not a key of `expect`; its keys are `outcome`, `fault`, `lines`, `lines-left-out`, `denied`, `out-of-phase`, `status`, `type`, `headers`, `redirect`, `content`, `content_file`, `emitted`, `not_emitted`, and `refused_calls`".to_owned()),
    ];
    for (step, expected) in cases {
        assert_eq!(refuse(&both, step), [expected], "{step}");
    }
    for outside in ["/etc/a", "../a", "a/./b", "a//b", "a\\\\b", "c:a", ""] {
        let step = format!("{call}\nmessage_file = \"{outside}\"");
        let shown = outside.replace("\\\\", "\\");
        let expected = format!(
            "9:16: `message_file` must be the path of a file below the folder of the test file, not `{shown}`"
        );
        assert_eq!(refuse(&both, &step), [expected], "{outside}");
    }
    assert_eq!(
        refuse("", call),
        [
            "2:1: a test with a `call` step must say when it is asked with `moment`, such as `moment = 2026-12-21T09:00:00Z`"
        ]
    );
    let theme = format!(
        "format = 1\nsite = \"s\"\n[[test]]\nname = \"t\"\n{MOMENT}[[test.step]]\n{call}\n"
    );
    assert_eq!(
        refused(&theme, &plain()),
        ["7:8: a theme has no endpoints; ask for an address with `get`"]
    );
}

#[test]
fn no_problem_shows_a_secret() {
    let refuse = |secrets: &str| {
        let keys = format!("{MOMENT}secrets = {secrets}\n");
        refused(&step_of(&keys, "call = \"/events.ics\""), &orders())
    };
    let cases = [
        (
            "{ other = \"s3cret\" }",
            "5:13: the manifest does not declare the secret `other`; those that it does are `signing`",
        ),
        (
            "{ signing = \"\" }",
            "5:23: the secret `signing` must be between 1 byte and 64 KiB long",
        ),
        (
            "{ signing = 7345 }",
            "5:23: a secret must be a string, not an integer",
        ),
        (
            "\"s3cret\"",
            "5:11: `secrets` must be a table, not a string",
        ),
    ];
    for (secrets, expected) in cases {
        assert_eq!(refuse(secrets), [expected]);
    }
    let damaged = refuse("{ signing = \"s3cret\" \"s3cret\" }");
    assert!(
        !damaged.is_empty() && !damaged.join(" ").contains("s3cret"),
        "{damaged:?}"
    );
}

/// A plugin that calls a service with a key, and one that it may wait for.
fn calls() -> Manifest {
    let text = "schema = 1\nid = \"acme/shop\"\nversion = \"1.0.0\"\nkind = \"plugin\"\n\
         host_interface = \"^0.3.5\"\nevents = [\"request.received\"]\n\
         [capabilities.observe-requests]\nneed = \"required\"\n\
         [capabilities.serve-endpoints]\nneed = \"required\"\n\
         [capabilities.call-services]\nneed = \"required\"\n\
         [listens.\"acme/till:paid\"]\n\
         [endpoints.calendar]\nmethod = \"GET\"\npath = \"events.ics\"\n\
         [services.\"api.mail.example\"]\nkey = { bearer = \"mail\" }\n\
         [services.\"pay.example:8443\"]\n";
    parse_manifest(&TomlFiles, Path::new("extension.toml"), text.as_bytes()).unwrap()
}

/// specs/028-outbound-network/contracts/test-file.md.
#[test]
fn the_answers_of_services_are_read() {
    let services = r#"services = [
  { host = "api.mail.example:443", method = "POST", path = "/v1/send?a=1", headers = { X-Kind = "a" }, message = "{}", note = "17", status = 201, type = "text/plain", answer_headers = { X-Id = "9" }, content = "ok" },
  { host = "pay.example:8443", status = 200, content_file = "messages/paid.bin" },
  { host = "pay.example:8443", fails = "timed-out" },
]
expect = { refused_calls = { chain = 1 } }"#;
    let keys = format!("{MOMENT}secrets = {{ mail = \"made up\" }}\n");
    let answer = |status, headers: &[(&str, &str)], content: &[u8]| {
        let headers = headers.iter();
        let headers = headers.map(|(name, value)| ((*name).to_owned(), value.as_bytes().to_vec()));
        ServiceAnswer::new(status, headers.collect(), content.to_vec())
    };
    let any = |gives| MadeUpAnswer {
        host: ServiceHost::parse("pay.example:8443").unwrap(),
        method: None,
        path: None,
        headers: BTreeMap::new(),
        message: None,
        note: None,
        gives,
    };
    let mail = MadeUpAnswer {
        host: ServiceHost::parse("api.mail.example").unwrap(),
        method: Some(ServiceMethod::Post),
        path: Some("/v1/send?a=1".to_owned()),
        headers: [("x-kind".to_owned(), "a".to_owned())].into(),
        message: Some(b"{}".to_vec()),
        note: Some("17".to_owned()),
        gives: answer(201, &[("x-id", "9"), ("content-type", "text/plain")], b"ok"),
    };
    let expected = [
        mail,
        any(answer(200, &[], &[0xff, 0])),
        any(Err(CallFailure::TimedOut { sent: true })),
    ];
    for step in [
        "send = \"request.received\"",
        "send = \"acme/till:paid\"",
        "call = \"/events.ics\"",
    ] {
        let text = step_of(&keys, &format!("{step}\n{services}"));
        let file = test_file(&text, &calls(), load, checked).unwrap();
        assert_eq!(file.tests[0].secrets.len(), 1);
        let read = &file.tests[0].steps[0];
        assert_eq!(read.services, expected, "{step}");
        assert_eq!(
            read.expect.refused_calls,
            Some([(CallRefusal::Chain, 1)].into())
        );
    }
}

#[test]
fn mistakes_in_the_answers_of_services_are_refused_at_their_places() {
    let refuse = |entry: &str| {
        let step = format!("send = \"request.received\"\nservices = {entry}");
        refused(&step_of("", &step), &calls())
    };
    let pay = "host = \"pay.example:8443\"";
    let large = format!(
        "[{{ {pay}, status = 200, content = \"{}\" }}]",
        "a".repeat((1 << 20) + 1)
    );
    let cases = [
        (
            "1",
            vec!["7:12: `services` must be an array, not an integer"],
        ),
        (
            "[1]",
            vec![
                "7:13: an entry of `services` must be a table, not an integer",
                "7:13: an entry of `services` must have the `host` of the service, as in `host = \"api.mail.example\"`",
                "7:13: an entry of `services` must say what comes of the call, with `status` or `fails`",
            ],
        ),
        (
            "[{ host = \"a.example\", status = 200 }]",
            vec![
                "7:22: the manifest does not declare the service `a.example`; those that it does are `api.mail.example`, and `pay.example:8443`",
            ],
        ),
        (
            "[{ host = 1, status = 200 }]",
            vec!["7:22: `host` must be a string, not an integer"],
        ),
        (
            &*format!("[{{ {pay}, status = 199 }}]"),
            vec!["7:51: `status` must be from 200 to 599, not 199"],
        ),
        (
            &*format!("[{{ {pay}, status = 200, waits = true }}]"),
            vec![
                "7:56: `waits` is not a key of an entry of `services`; its keys are `host`, `method`, `path`, `headers`, `message`, `note`, `status`, `fails`, `type`, `answer_headers`, `content`, and `content_file`",
            ],
        ),
        (
            &*format!("[{{ {pay}, fails = \"late\" }}]"),
            vec![
                "7:50: `fails` cannot be `late`; it is one of `not-permitted`, `not-found`, `no-proxy`, `no-connection`, `bad-certificate`, `timed-out`, `broken-off`, `too-large`, `bad-answer`, `gave-key`, `no-key`, and `paused`",
            ],
        ),
        (
            &*format!("[{{ {pay}, fails = \"no-key\", status = 200, content = \"a\" }}]"),
            vec![
                "7:69: a call that fails has no answer; delete this, or `fails`",
                "7:84: a call that fails has no answer; delete this, or `fails`",
            ],
        ),
        (
            &*format!("[{{ {pay}, method = \"TRACE\", status = 200 }}]"),
            vec![
                "7:51: `method` cannot be `TRACE`; it is one of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, and `DELETE`",
            ],
        ),
        (
            &*large,
            vec![
                "7:13: a plugin would never get this answer: the call would end as `too-large`, which `fails = \"too-large\"` says",
            ],
        ),
    ];
    for (entry, expected) in cases {
        assert_eq!(
            refuse(entry),
            expected,
            "{}",
            entry.get(..90).unwrap_or(entry)
        );
    }
}

/// A plugin with the settings `days`, `since`, and `rates`.
fn adaptable() -> Manifest {
    manifest(
        "request.received",
        "[capabilities.read-settings]\nneed = \"required\"\n\
         [capabilities.observe-requests]\nneed = \"required\"\n\
         [settings.days]\ntype = \"integer\"\nmax = 90\ndefault = 14\n\
         [settings.since]\ntype = \"date\"\n\
         [settings.rates]\ntype = \"group\"\n[settings.rates.fields.country]\ntype = \"text\"\n\
         max_length = 2\n",
    )
}

/// What each test of `text` gives of `days` and `since`, and the settings that are refused with the message of
/// each.
fn configured(text: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let manifest = adaptable();
    let file = test_file(text, &manifest, load, checked).unwrap();
    let base = BaseAddress::parse(TestFile::BASE).unwrap();
    let tests = file.tests.iter().map(|test| {
        let GivenSettings { values, refused } = &test.settings;
        let settings = Settings::new(
            &manifest.settings,
            values,
            &base,
            domain::media::Library::NONE,
        )
        .unwrap();
        let read = ["days", "since"].map(|name| format!("{name} {:?}", settings.read(name)));
        let refused = refused.iter();
        let refused = refused.map(|one| format!("{} => {}", one.setting, one.message));
        (read.to_vec(), refused.collect())
    });
    tests.collect()
}

/// specs/029-extension-configuration/contracts/test-file.md.
#[test]
fn a_test_gives_settings_before_those_for_every_test() {
    let text = r#"format = 1
[settings]
days = 365
since = 2026-12-24T08:00:00Z

[[test]]
name = "its own"
settings = { days = 1 }

[[test]]
name = "those for every test"
refused_settings = ["days"]

[[test]]
name = "wrong"
settings = { since = 2026-12-24T08:00:00+01:00, rates = [{ country = "AUT" }], dayz = 5, days = "a week" }
refused_settings = ["since", "rates[1].country", "dayz", "days", "days"]
"#;
    let given = |days: &str, since: &str| vec![format!("days {days}"), format!("since {since}")];
    let since = r#"Value("\"2026-12-24T08:00:00Z\"")"#;
    let expected = [
        (given("Value(\"1\")", since), vec![]),
        (
            given("Value(\"14\")", since),
            vec!["days => `days` is above the maximum, 90".to_owned()],
        ),
        (
            given("Value(\"14\")", "NoValue"),
            [
                "since => `since` must be a date and time in UTC, such as 2026-12-17T08:30:00Z",
                "rates[1].country => `rates[1].country` must be at most 2 characters long",
                "dayz => `dayz` is not a setting of this extension; expected one of `days`, `since`, `rates`; did you mean `days`?",
                "days => `days` must be an integer, but is a string",
            ]
            .map(str::to_owned)
            .to_vec(),
        ),
    ];
    assert_eq!(configured(text), expected);
    let file = test_file(text, &adaptable(), load, checked).unwrap();
    let places = ["days", "dayz", "rates[1].country", "since"].map(str::to_owned);
    assert_eq!(file.tests[2].refused_settings, places.into());
    // An extension that declares none has none.
    let one = "format = 1\n[settings]\ndays = 1\n[[test]]\nname = \"t\"\n";
    let refused = &read(one).tests[0].settings.refused;
    assert_eq!(
        refused[0].message,
        "`days` is not a setting of this extension; delete it: this version of the extension declares no settings"
    );
}

#[test]
fn mistakes_about_settings_have_their_line_and_column() {
    let text = r#"format = 1
settings = 5
[[test]]
name = "a"
settings = []
refused_settings = "days"
[[test]]
name = "b"
refused_settings = [5, "days"]
start = {}
[[test.step]]
send = "request.received"
[[test]]
name = "c"
refused_settings = []
[[test.step]]
send = "request.received"
"#;
    assert_eq!(
        refused(text, &adaptable()),
        [
            "2:12: `settings` must be a table, not an integer",
            "5:12: `settings` must be a table, not an array",
            "6:20: `refused_settings` must be an array, not a string",
            "9:21: a place of `refused_settings` must be a string, not an integer",
            "10:9: a test with `refused_settings` has no `start`: a server would not load the extension",
            "11:1: a test with `refused_settings` has no `step`: a server would not load the extension",
        ]
    );
}

/// All time is in UTC (specs/029-extension-configuration FR-002).
#[test]
fn a_moment_is_in_utc() {
    let of = |moment: &str| {
        let text = format!("format = 1\n[[test]]\nname = \"t\"\nmoment = {moment}\n");
        test_file(&text, &hello(), load, checked)
    };
    assert!(of("2026-12-21T09:00:00Z").is_ok());
    for other in [
        "2026-12-21T10:00:00+01:00",
        "2026-12-21T09:00:00",
        "2026-12-21",
    ] {
        let problems = of(other).unwrap_err();
        assert_eq!(
            problems[0].to_string(),
            "4:10: `moment` must be a date and a time in UTC, such as 2026-12-21T09:00:00Z"
        );
    }
}

/// specs/036-content-components contracts/sdk.md: a test of a component, which has no steps.
#[test]
fn a_test_of_a_component_has_markdown_and_what_comes_of_it() {
    let file = read(
        "format = 1\n[[test]]\nname = \"a\"\ncomponent = \"\"\"\n<acme-hello-notice>\n\"\"\"\n\
         expect = { html = \"<p>x</p>\", problems = [\"unknown-value\", \"missing-value\"] }\n\
         [[test]]\nname = \"b\"\ncomponent = \"x\"\nexpect.html = \"\"\n",
    );
    let uses: Vec<_> = file
        .tests
        .iter()
        .map(|test| test.component.clone())
        .collect();
    assert_eq!(
        uses,
        [
            Some(ComponentUse {
                body: "<acme-hello-notice>\n".to_owned(),
                library: None,
                html: Some("<p>x</p>".to_owned()),
                problems: vec!["unknown-value".to_owned(), "missing-value".to_owned()],
            }),
            Some(ComponentUse {
                body: "x".to_owned(),
                library: None,
                html: Some(String::new()),
                problems: vec![],
            }),
        ]
    );
    assert!(file.tests.iter().all(|test| test.steps.is_empty()));

    let theme = refused(
        "format = 1\n[[test]]\nname = \"a\"\ncomponent = \"x\"\nexpect.html = \"\"\n",
        &plain(),
    );
    assert_eq!(
        theme,
        ["4:13: `component` is only for the tests of a plugin"]
    );

    let nothing = "a test with `component` must say in `expect` what visitors get, as `html`, or which `problems` there \
                   are";
    let codes = "it is one of `unknown-component`, `component-taken`, `unknown-value`, `invalid-component-value`, \
                 `missing-value`, `misplaced-component`, `unknown-pattern`, `pattern-loop`, and `too-many-components`";
    for (test, expected) in [
        ("component = \"x\"\n", vec![format!("4:13: {nothing}")]),
        ("component = \"x\"\nexpect = {}\n", vec![format!("5:10: {nothing}")]),
        (
            "component = 1\nexpect = { html = 2, page = \"x\" }\n",
            vec![
                "4:13: `component` must be a string, not an integer".to_owned(),
                "5:19: `html` must be a string, not an integer".to_owned(),
                "5:22: `page` is not a key of `expect` of a test with `component`; its keys are `html`, and `problems`"
                    .to_owned(),
            ],
        ),
        (
            "component = \"x\"\ngrants = []\nexpect = { problems = [\"wrong\", 1] }\n",
            vec![
                "5:1: `grants` is not a key of a test with `component`; its keys are `name`, `library`, `component`, and `expect`"
                    .to_owned(),
                format!("6:24: `wrong` is nothing that can be wrong with a component; {codes}"),
                "6:33: a problem must be a string, not an integer".to_owned(),
            ],
        ),
    ] {
        assert_eq!(refused(
                &format!("format = 1\n[[test]]\nname = \"a\"\n{test}"),
                &hello()
            ), expected, "{test}");
    }
}

/// A plugin that provides media with one value.
fn photocloud() -> Manifest {
    let media = "schema = 1\nid = \"acme/photocloud\"\nversion = \"1.0.0\"\nkind = \"plugin\"\n\
        host_interface = \"^0.3.14\"\n[capabilities.serve-media]\nneed = \"required\"\n\
        [media]\ndescription = \"x\"\naddress = \"https://{account}.photocloud.example/{name}\"\n\
        [media.values.account]\ndescription = \"x\"\n";
    parse_manifest(&TomlFiles, Path::new("extension.toml"), media.as_bytes()).unwrap()
}

/// specs/037-media-references contracts/sdk.md: the values of a library, whose provider is the plugin.
#[test]
fn a_test_can_have_a_library() {
    let test = |library: &str| {
        format!(
            "format = 1\n[[test]]\nname = \"a\"\n{library}component = \"x\"\nexpect.html = \"\"\n"
        )
    };
    let given = test("library = { account = \"regatta\" }\n");
    let file = test_file(&given, &photocloud(), load, checked).unwrap();
    let library = file.tests[0].component.clone().unwrap().library.unwrap();
    let sources: Vec<_> = library
        .sources()
        .map(|(name, plugin, hosts)| format!("{name} {plugin} {hosts:?}"))
        .collect();
    assert_eq!(
        sources,
        ["test acme/photocloud Ok({\"regatta.photocloud.example\"})"]
    );
    let without = test_file(&test(""), &photocloud(), load, checked).unwrap();
    assert_eq!(without.tests[0].component.clone().unwrap().library, None);

    for (library, expected) in [
        (
            "library = {}\n",
            vec!["4:11: `library`: the value `account` is missing"],
        ),
        (
            "library = { account = \"a\", plan = \"b\" }\n",
            vec!["4:11: `library`: the plugin has no value `plan`"],
        ),
        (
            "library = { account = 1 }\n",
            vec![
                "4:11: `library`: the value `account` is missing",
                "4:23: the value `account` must be a string, not an integer",
            ],
        ),
        (
            "library = \"photos\"\n",
            vec![
                "4:11: `library` must be a table, not a string",
                "4:11: `library`: the value `account` is missing",
            ],
        ),
    ] {
        assert_eq!(
            refused(&test(library), &photocloud()),
            expected,
            "{library}"
        );
    }
    let odd = refused(&test("library = { \"A b\" = \"a b\" }\n"), &photocloud());
    assert_eq!(odd[0], "4:11: `library`: the value `account` is missing");
    assert!(
        odd[1].starts_with("4:13: the name of the value `A b` "),
        "{odd:?}"
    );
    assert!(odd[2].starts_with("4:21: the value `A b` "), "{odd:?}");
    assert_eq!(
        refused(&test("library = {}\n"), &hello()),
        ["4:11: `library` is only for the tests of a plugin that provides media"]
    );
}
