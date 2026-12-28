//! The tests of plugins: the inputs of each event, and how a step compares with what it expects
//! (specs/024-extension-sdk/data-model.md, *Tests*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::{BTreeMap, BTreeSet};

use domain::address::Address;
use domain::configuration::BaseAddress;
use domain::content::{ContentChange, ContentKind, FieldRules, TypeSlug, Written};
use domain::extension::trial::{
    Answered, Difference, EndpointSent, Expectation, ExpectedAnswer, ExpectedReply, Get,
    GivenSettings, Inputs, Level, Line, MadeCall, MadeUpAnswer, MadeUpSecret, Outcome,
    RefusedSetting, Replied, Sent, Step, StepResult, TestFile, Trial, Unsettled,
};
use domain::extension::{Capability, Ending, Event, EventName, HostCall, Need, Requests};
use domain::feed::FeedFormat;
use domain::html::RenderedContent;
use domain::plugin_event::{
    Declaration, Emission, EmitRefusal, EventShape, LocalEventName, ValueName, ValueUse,
};
use domain::proposal::{Decision, Proposal, ProposalRefusal, ProposalRules};
use domain::repository::CommitId;
use domain::service::{
    CallFailure, CallRefusal, ServiceAnswer, ServiceCall, ServiceHost, ServiceMethod,
};
use domain::setting::{
    About, FileValues, Reading, SettingDeclaration, SettingDeclarations, SettingName, SettingType,
    Settings,
};
use domain::template::{Decimal, Value};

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
        shows: None,
        services: Vec::new(),
        sent: Sent::Event(Inputs::defaults(EventName::SystemStarted)),
        expect: Expectation::default(),
    };
    let trial = |name: &str| Trial {
        name: text(name),
        steps: vec![step.clone()],
        ..Trial::default()
    };
    let file = TestFile {
        site: None,
        tests: vec![trial("one"), trial("two")],
    };
    assert_eq!(TestFile::FORMAT, 1);
    let names: Vec<&str> = file.tests.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["one", "two"]);
    let sent = Sent::Event(Inputs::defaults(EventName::SystemStarted));
    assert_eq!(file.tests[0].steps[0].sent, sent);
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

/// The settings `title`, a list of texts, and `days`, a required integer.
fn declared() -> SettingDeclarations {
    let one = |name, of, list, required| {
        let about = About {
            required,
            ..About::default()
        };
        let name = SettingName::new(name).unwrap();
        SettingDeclaration::single(name, about, (of, list), FieldRules::default(), None).unwrap()
    };
    let title = one("title", SettingType::LongText, true, false);
    SettingDeclarations::new(vec![title, one("days", SettingType::Integer, false, true)]).unwrap()
}

/// What a test with the settings `written`, of which `refused` are refused, comes to, when it expects that of
/// `expected`.
fn settled(
    written: &[(&str, Written<'_>)],
    refused: &[&str],
    expected: &[&str],
) -> Result<Settings, Unsettled> {
    let refused = refused.iter().map(|setting| RefusedSetting {
        setting: text(setting),
        message: text("is wrong"),
    });
    let (values, problems) = declared().read(written);
    assert_eq!(problems, []);
    let trial = Trial {
        settings: GivenSettings {
            values,
            refused: refused.collect(),
        },
        refused_settings: expected.iter().map(|one| text(one)).collect(),
        ..Trial::default()
    };
    trial.settle(
        (&declared(), &FileValues::default()),
        &BaseAddress::parse(TestFile::BASE).unwrap(),
    )
}

/// specs/029-extension-configuration/contracts/test-file.md.
#[test]
fn a_test_has_settings_unless_one_is_refused() {
    let days = ("days", Written::Integer(3));
    let settings = settled(std::slice::from_ref(&days), &[], &[]).unwrap();
    assert_eq!(settings.read("days"), Reading::Value("3"));
    assert_eq!(settings.read("title"), Reading::NoValue);

    // Each with what is refused, and with the fields that differ.
    let unsettled = |written: &[_], refused: &[&str], expected: &[&str]| {
        let Unsettled {
            refused,
            differences,
        } = settled(written, refused, expected).unwrap_err();
        let refused: Vec<_> = refused.into_iter().map(|one| one.setting).collect();
        let differences: Vec<_> = differences.iter().map(ToString::to_string).collect();
        (refused.join(" "), differences.join(" | "))
    };
    let given = || vec![days.clone()];
    assert_eq!(
        unsettled(&[], &[], &[]),
        (
            text("days"),
            text(
                "settings.days: expected a value that is taken, found `days` needs a value, and has none"
            )
        )
    );
    assert_eq!(unsettled(&[], &[], &["days"]), (text("days"), text("")));
    // A value that is refused is not missing as well.
    assert_eq!(unsettled(&[], &["days"], &["days"]).0, "days");
    assert_eq!(
        unsettled(&[], &["days[1].a"], &["days[1].a"]).0,
        "days[1].a"
    );
    assert_eq!(
        unsettled(&[], &["title"], &["title"]),
        (
            text("title days"),
            text(
                "settings.days: expected a value that is taken, found `days` needs a value, and has none"
            )
        )
    );
    assert_eq!(
        unsettled(&given(), &[], &["title"]),
        (
            text(""),
            text("settings.title: expected a refusal, found none")
        )
    );
    // No two texts of a list are the same.
    let long: Vec<_> = (0..10)
        .map(|at| at.to_string() + &"a".repeat(6_599))
        .collect();
    let title = Written::List(long.iter().map(|one| Written::Text(one)).collect());
    let written = [days.clone(), ("title", title)];
    assert_eq!(
        unsettled(&written, &[], &[RefusedSetting::ALL]),
        (text("*"), text(""))
    );
    let Unsettled { refused, .. } = settled(&written, &[], &[]).unwrap_err();
    let size = 10 * (6_600 + 3) - 1 + r#"{"title":[],"days":3}"#.len();
    assert_eq!(
        refused[0].message,
        format!("the values take {size} bytes, and may take 65536")
    );
}

#[test]
fn the_defaults_are_the_events_that_a_server_builds_from_the_same_inputs() {
    let zeroes = CommitId::from_bytes([0; 20]);
    let expected = [
        Event::request("GET", "/", None, None, &[]),
        Event::content(&ContentKind::Post, "/"),
        Event::answering(200, None, &[]),
        Event::sent(200, None, 0, true, 0),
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
                feed: Some(FeedFormat::Atom),
                method: text("POST"),
                path: text("/hello"),
                query: Some(text("a=1")),
                headers: headers(&[("user-agent", &long), ("cookie", "secret")]),
            },
            Event::request(
                "POST",
                "/hello",
                Some("a=1"),
                Some(FeedFormat::Atom),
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
                feed: Some(FeedFormat::Rss),
                status: 404,
                headers: headers(&[("content-type", "text/html")]),
            },
            Event::answering(
                404,
                Some(FeedFormat::Rss),
                &[("content-type", b"text/html".as_slice())],
            ),
        ),
        (
            Inputs::Sent {
                feed: Some(FeedFormat::Rss),
                status: 500,
                bytes: 12,
                complete: false,
                milliseconds: 3,
            },
            Event::sent(500, Some(FeedFormat::Rss), 12, false, 3),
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
        feed: None,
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
            "overdue",
            "over-budget",
            "bad-answer",
            "busy",
            "used-up",
            "not-loaded",
            "not-subscribed",
            "quarantined",
            "not-called",
            "no-secret",
            "too-large",
            "unproven",
        ]
    );
    assert!(Outcome::OverBudget.admits(Outcome::OutOfWork));
    assert!(Outcome::OverBudget.admits(Outcome::OutOfTime));
    assert!(Outcome::OverBudget.admits(Outcome::UsedUp));
    assert!(!Outcome::OverBudget.admits(Outcome::Fault));
    assert!(!Outcome::OutOfWork.admits(Outcome::OutOfTime));
    let endings = [
        (Ending::Completed, Outcome::Completed),
        (Ending::Fault { reason: text("x") }, Outcome::Fault),
        (Ending::OutOfWork, Outcome::OutOfWork),
        (Ending::OutOfTime, Outcome::OutOfTime),
        (Ending::Overdue, Outcome::Overdue),
        (Ending::UsedUp, Outcome::UsedUp),
        (Ending::BadAnswer { reason: text("x") }, Outcome::BadAnswer),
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

/// The proposal `json` of a plugin.
fn proposal(json: &str) -> Proposal {
    let base = BaseAddress::parse(TestFile::BASE).unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made: false,
    };
    Proposal::parse(json.as_bytes(), &rules, |html| Some(html.to_owned())).unwrap()
}

/// The event `event` that a plugin emitted, with `data`.
fn emission(event: &str, data: &str) -> Emission {
    let values = [("product", "text"), ("price", "number?")];
    let values =
        values.map(|(name, of)| (ValueName::new(name).unwrap(), ValueUse::parse(of).unwrap()));
    let declaration = Declaration {
        shape: EventShape::new(values).unwrap(),
        description: None,
    };
    let declared = [(LocalEventName::new(event).unwrap(), declaration)].into();
    let json = format!(r#"{{"event":"{event}","data":{data}}}"#);
    Emission::parse(json.as_bytes(), &declared).unwrap()
}

/// What a step found: a fault, two lines, one left out, a denial, and a call out of phase.
fn found() -> StepResult {
    StepResult {
        robots: None,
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
        proposals: vec![proposal(r#"{"status":410}"#)],
        refused: [(ProposalRefusal::Value, 1)].into(),
        emitted: vec![emission(
            "product.viewed",
            r#"{"product":"A-17","price":12}"#,
        )],
        not_emitted: [(EmitRefusal::Values, 2)].into(),
        refused_calls: [(CallRefusal::Room, 1)].into(),
        calls: Vec::new(),
        decisions: vec![Decision::Applied, Decision::NotHere],
        work: 41,
        answer: None,
        reply: None,
        sitemap: None,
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
        proposals: Some(found().proposals),
        refused: Some(found().refused),
        emitted: Some(found().emitted),
        not_emitted: Some(found().not_emitted),
        refused_calls: Some(found().refused_calls),
        decisions: Some(found().decisions),
        ..Expectation::default()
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
        proposals: Some(vec![
            proposal(r#"{"redirect":"/new/"}"#),
            proposal(r#"{"insert":"body-end","html":"<hr>"}"#),
        ]),
        refused: Some([(ProposalRefusal::Markup, 2)].into()),
        emitted: Some(vec![
            emission("product.viewed", r#"{"product":"A-17"}"#),
            emission("sold", r#"{"product":"\"é\""}"#),
        ]),
        not_emitted: Some([(EmitRefusal::TooMany, 1)].into()),
        refused_calls: Some([(CallRefusal::Malformed, 1)].into()),
        decisions: Some(Vec::new()),
        ..Expectation::default()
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
            difference(
                "proposals",
                &format!(
                    "[{}, {}]",
                    proposal(r#"{"redirect":"/new/"}"#).to_json(),
                    proposal(r#"{"insert":"body-end","html":"<hr>"}"#).to_json()
                ),
                r#"[{"status":410}]"#
            ),
            difference("refused.value", "0", "1"),
            difference("refused.markup", "2", "0"),
            difference(
                "emitted",
                r#"[{"event":"product.viewed","values":{"product":"A-17"}}, {"event":"sold","values":{"product":"\"é\""}}]"#,
                r#"[{"event":"product.viewed","values":{"price":12.0,"product":"A-17"}}]"#
            ),
            difference("not_emitted.too-many", "1", "0"),
            difference("not_emitted.values", "0", "2"),
            difference("refused_calls.malformed", "1", "0"),
            difference("refused_calls.room", "0", "1"),
            difference("decisions", "[]", "[applied, not-here]"),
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

/// What a theme answered: a page with a title, a body, and a list.
fn answered() -> StepResult {
    let hot = RenderedContent {
        html: text("<p>Hot</p>"),
        outline: Vec::new(),
        uses: Vec::new(),
    };
    let context = Value::fields([
        ("title", Value::text("Soup")),
        ("body", Value::Html(hot.into())),
        ("servings", Value::Integer(4)),
        ("rating", Value::Decimal(Decimal::new(2.5).unwrap())),
        ("vegan", Value::Bool(true)),
        (
            "items",
            Value::list([Value::fields([("title", Value::text("One"))])]),
        ),
    ]);
    StepResult {
        answer: Some(Answered {
            route: text("GET home"),
            status: 200,
            headers: headers(&[("cache-control", "no-cache")]),
            template: Some((text("home"), context)),
            theme: Some(text("acme/plain")),
            tried: vec![text("front-page"), text("home")],
            page: Some(format!("{}<h1>Soup</h1>", "é".repeat(300))),
            redirect: None,
            built_in: false,
            entries: Some(vec![text("/a/"), text("/b/")]),
        }),
        ..StepResult::not_run(Outcome::Completed)
    }
}

fn expects(answer: ExpectedAnswer) -> Expectation {
    Expectation {
        answer,
        ..Expectation::default()
    }
}

#[test]
fn an_answer_holds_when_each_part_that_is_expected_does() {
    let context = [
        ("title", Value::text("Soup")),
        ("body", Value::text("<p>Hot</p>")),
        ("servings", Value::Integer(4)),
        ("rating", Value::Decimal(Decimal::new(2.5).unwrap())),
        ("vegan", Value::Bool(true)),
        ("items.0.title", Value::text("One")),
    ];
    let expected = expects(ExpectedAnswer {
        route: Some(text("GET home")),
        status: Some(200),
        template: Some(text("home")),
        theme: Some(text("acme/plain")),
        tried: Some(vec![text("front-page"), text("home")]),
        headers: headers(&[("cache-control", "no-cache")]),
        context: context.map(|(path, value)| (text(path), value)).into(),
        page: vec![text("<h1>Soup</h1>")],
        page_without: vec![text("<h2>")],
        redirect: None,
        built_in: Some(false),
        entries: Some(vec![text("/a/"), text("/b/")]),
    });
    assert_eq!(expected.compare(&answered()), []);
    let moved = StepResult {
        answer: Some(Answered {
            route: text("GET home"),
            status: 301,
            headers: BTreeMap::new(),
            template: None,
            theme: None,
            tried: Vec::new(),
            page: None,
            redirect: Some(text("/new/")),
            built_in: false,
            entries: None,
        }),
        ..StepResult::not_run(Outcome::Completed)
    };
    let redirect = expects(ExpectedAnswer {
        status: Some(301),
        redirect: Some(text("/new/")),
        ..ExpectedAnswer::default()
    });
    assert_eq!(redirect.compare(&moved), []);
    assert_eq!(
        redirect.compare(&answered()),
        [
            difference("status", "301", "200"),
            difference("redirect", "/new/", "nothing"),
        ]
    );
}

#[test]
fn each_part_of_an_answer_that_differs_is_told_in_order() {
    let context = [
        ("body", Value::text("x")),
        ("items", Value::Integer(1)),
        ("items.7.title", Value::text("x")),
        ("items.0", Value::Integer(1)),
        ("title.more", Value::Integer(1)),
        ("vegan", Value::Bool(false)),
    ];
    let expected = expects(ExpectedAnswer {
        route: Some(text("GET post")),
        status: Some(404),
        template: Some(text("post")),
        theme: Some(text("acme/harbour")),
        tried: Some(vec![text("post")]),
        headers: headers(&[("cache-control", "no-store"), ("vary", "cookie")]),
        context: context.map(|(path, value)| (text(path), value)).into(),
        page: vec![text("<h1>Stew</h1>"), text("Soup")],
        page_without: vec![text("Soup")],
        redirect: Some(text("/new/")),
        built_in: Some(true),
        entries: Some(vec![text("/b/")]),
    });
    let differences = expected.compare(&answered());
    let near = format!("\"{}<h1>Soup</h1>\"", "é".repeat(50));
    let near_soup = format!("\"{}<h1>Soup</h1>\"", "é".repeat(46));
    assert_eq!(
        differences,
        [
            difference("route", "GET post", "GET home"),
            difference("status", "404", "200"),
            difference("template", "post", "home"),
            difference("theme", "acme/harbour", "acme/plain"),
            difference("tried", "[\"post\"]", "[\"front-page\", \"home\"]"),
            difference("headers.cache-control", "no-store", "no-cache"),
            difference("headers.vary", "cookie", "nothing"),
            difference("context.body", "\"x\"", "\"<p>Hot</p>\""),
            difference("context.items", "1", "a list of 1"),
            difference("context.items.0", "1", "named values"),
            difference("context.items.7.title", "\"x\"", "nothing"),
            difference("context.title.more", "1", "nothing"),
            difference("context.vegan", "false", "true"),
            difference("page", "a page with \"<h1>Stew</h1>\"", &near),
            difference("page-without", "a page without \"Soup\"", &near_soup),
            difference("redirect", "/new/", "nothing"),
            difference("built_in", "true", "false"),
            difference("entries", "[\"/b/\"]", "[\"/a/\", \"/b/\"]"),
        ]
    );
}

#[test]
fn a_page_is_expected_where_there_is_none() {
    let expected = expects(ExpectedAnswer {
        route: Some(text("GET home")),
        context: [(text("title"), Value::text("Soup"))].into(),
        page: vec![text("a")],
        page_without: vec![text("b")],
        entries: Some(Vec::new()),
        theme: Some(text("acme/plain")),
        ..ExpectedAnswer::default()
    });
    assert_eq!(
        expected.compare(&StepResult::not_run(Outcome::NotCalled)),
        [
            difference("route", "GET home", "nothing"),
            difference("theme", "acme/plain", "nothing"),
            difference("context.title", "\"Soup\"", "nothing"),
            difference("page", "a page with \"a\"", "no page"),
            difference("page-without", "a page without \"b\"", "no page"),
            difference("entries", "[]", "nothing"),
        ]
    );
}

#[test]
fn an_address_is_asked_for_by_its_path_and_its_query() {
    let get = |address: &str| Get {
        address: text(address),
        ..Get::default()
    };
    assert_eq!(get("/a/?b=c?d").parts(), ("/a/", Some("b=c?d")));
    assert_eq!(get("/a/").parts(), ("/a/", None));
    let trial = |sent: Sent| Trial {
        steps: vec![Step {
            shows: None,
            services: Vec::new(),
            sent,
            expect: Expectation::default(),
        }],
        ..Trial::default()
    };
    let asks = trial(Sent::Get(get("/")));
    let sends = trial(Sent::Event(Inputs::defaults(EventName::SystemStarted)));
    assert!(asks.asks() && !sends.asks());
    let file = |tests| TestFile { site: None, tests };
    assert!(file(vec![sends.clone(), asks]).asks());
    assert!(!file(vec![sends]).asks());
}

/// specs/026-plugin-response-proposals/contracts/test-file.md: what a plugin may propose depends on what
/// its event tells.
#[test]
fn an_event_tells_the_path_and_whether_the_page_is_made() {
    let of = |name| {
        let inputs = Inputs::defaults(name);
        (inputs.path().to_owned(), inputs.page_is_made())
    };
    assert_eq!(of(EventName::RequestReceived), (text("/"), false));
    assert_eq!(of(EventName::ContentResolved), (text("/"), false));
    for name in [
        EventName::ResponseAnswering,
        EventName::ResponseSent,
        EventName::SystemStarted,
        EventName::SystemStopping,
        EventName::ContentChanged,
    ] {
        assert_eq!(of(name), (String::new(), true));
    }
}

/// specs/039-live-content-updates contracts/sdk.md: a test tells as much as one event can, and what a server would.
#[test]
fn a_test_tells_changes_as_a_server_does() {
    let page = |number: usize| {
        let address = Address::new([format!("p{number}")]).unwrap_or_else(|_| Address::home());
        ContentChange::published(ContentKind::Page, address)
    };
    let changes: Vec<_> = (0..60).map(page).collect();
    let few: Vec<_> = changes.iter().take(3).cloned().collect();
    let told = |changes: &[ContentChange]| {
        let changes = changes.to_vec();
        let inputs = Inputs::Changed { changes };
        assert_eq!(inputs.name(), EventName::ContentChanged);
        inputs.event()
    };
    assert_eq!([told(&few)], *Event::changed(&few));
    assert_eq!(told(&changes).data().matches("\"page\"").count(), 50);
    let none = "{\"changes\":[],\"part\":1,\"parts\":1}";
    assert_eq!(told(&[]).data(), none);
    let default = Inputs::defaults(EventName::ContentChanged).event();
    let post = "{\"change\":\"published\",\"kind\":\"post\",\"address\":\"/\"}";
    assert!(default.data().contains(post), "{}", default.data());
}

/// A step that was answered `status` with `content` of the type `of`.
fn replied(status: u16, of: &str, content: &[u8]) -> StepResult {
    StepResult {
        reply: Some(Replied {
            status,
            headers: headers(&[("content-type", of), ("location", "/a/")]),
            content: content.to_vec(),
        }),
        ..StepResult::not_run(Outcome::Completed)
    }
}

/// specs/027-plugin-endpoints/contracts/test-file.md.
#[test]
fn what_an_endpoint_answers_is_compared() {
    let expected = |content: &[u8]| Expectation {
        reply: ExpectedReply {
            status: Some(200),
            of: Some(text("text/plain")),
            headers: headers(&[("content-type", "text/plain; charset=utf-8")]),
            redirect: Some(text("/a/")),
            content: Some(content.to_vec()),
        },
        ..Expectation::default()
    };
    let good = replied(200, "text/plain; charset=utf-8", b"paid");
    assert_eq!(expected(b"paid").compare(&good), []);
    let other = replied(404, "image/png", &[0xff, 0]);
    assert_eq!(
        expected(b"paid").compare(&other),
        [
            difference("status", "200", "404"),
            difference("type", "text/plain", "image/png"),
            difference(
                "headers.content-type",
                "text/plain; charset=utf-8",
                "image/png"
            ),
            difference("content", "4 bytes", "2 other bytes"),
        ]
    );
    // Nothing was asked.
    let none = expected(b"paid").compare(&StepResult::not_run(Outcome::NotLoaded));
    let found: Vec<_> = none.iter().map(|one| &*one.found).collect();
    assert_eq!(found, ["nothing", "nothing", "nothing", "nothing", "\"\""]);
    // Of long texts, the part is shown where they are no longer the same.
    let long = |end: &str| "ü".repeat(1000) + end;
    let found = replied(200, "text/plain; charset=utf-8", long("b").as_bytes());
    let differences = expected(long("a").as_bytes()).compare(&found);
    let near = "ü".repeat(50);
    let shown = |end: &str| format!("\"{near}{end}\"");
    assert_eq!(
        differences,
        [difference("content", &shown("a"), &shown("b"))]
    );
}

#[test]
fn a_request_to_an_endpoint_has_a_path_and_a_query() {
    let sent = |address: &str| EndpointSent {
        address: text(address),
        method: text(EndpointSent::METHOD),
        headers: BTreeMap::new(),
        message: Vec::new(),
        signed: None,
    };
    assert_eq!(sent("/a?b=1").parts(), ("/a", Some("b=1")));
    assert_eq!(sent("/a").parts(), ("/a", None));
    let step = Step {
        shows: None,
        services: Vec::new(),
        sent: Sent::Endpoint(sent("/a")),
        expect: Expectation::default(),
    };
    let trial = Trial {
        steps: vec![step],
        ..Trial::default()
    };
    assert!(trial.calls() && !trial.asks());
    assert!(!Trial::default().calls());
}

#[test]
fn a_secret_of_a_test_is_never_shown() {
    let secret = MadeUpSecret::new("made up").unwrap();
    assert_eq!(secret.value().unwrap().expose(), b"made up");
    assert_eq!(format!("{secret:?}"), "[redacted]");
    assert!(MadeUpSecret::new("").is_err());
}

fn host(name: &str) -> ServiceHost {
    ServiceHost::parse(name).unwrap()
}

/// A call of `service` that was made.
fn made(service: &str, path: &str) -> MadeCall {
    let head = format!(
        r#"{{"service":"{service}","method":"POST","path":"{path}","headers":[["X-A","1"]],"note":"order 17"}}"#
    );
    MadeCall {
        call: ServiceCall::parse(head.as_bytes(), b"{}".to_vec()).unwrap(),
        waited: false,
        outcome: "answered",
    }
}

/// An answer that wants nothing of the call but its service.
fn any(service: &str) -> MadeUpAnswer {
    MadeUpAnswer {
        host: host(service),
        method: None,
        path: None,
        headers: BTreeMap::new(),
        message: None,
        note: None,
        gives: ServiceAnswer::new(200, Vec::new(), Vec::new()),
    }
}

/// What the `services` of a step say of the calls that were `made`.
fn called(services: Vec<MadeUpAnswer>, made: Vec<MadeCall>) -> Vec<Difference> {
    let step = Step {
        shows: None,
        sent: Sent::Event(Inputs::defaults(EventName::RequestReceived)),
        services,
        expect: Expectation::default(),
    };
    step.compare(&StepResult {
        calls: made,
        ..StepResult::not_run(Outcome::Completed)
    })
}

/// specs/028-outbound-network/contracts/test-file.md: one entry answers one call, in order for each host.
#[test]
fn each_answer_of_a_service_has_its_call() {
    let full = MadeUpAnswer {
        method: Some(ServiceMethod::Post),
        path: Some(text("/2")),
        headers: headers(&[("x-a", "1")]),
        message: Some(b"{}".to_vec()),
        note: Some(text("order 17")),
        gives: Err(CallFailure::Paused),
        ..any("b.example")
    };
    let calls = || vec![made("b.example", "/2"), made("a.example", "/1")];
    // The order of different hosts does not matter.
    assert_eq!(called(vec![any("a.example"), full.clone()], calls()), []);
    let twice = vec![any("b.example"), full, any("a.example")];
    assert_eq!(
        called(twice, calls()),
        [difference("services.2", "a call of `b.example`", "none")]
    );
    assert_eq!(
        called(vec![any("b.example")], calls()),
        [difference(
            "services",
            "an entry for each call",
            "`POST a.example/1`, which has none"
        )]
    );
}

#[test]
fn each_part_of_a_call_that_differs_is_told_in_order() {
    let other = MadeUpAnswer {
        method: Some(ServiceMethod::Get),
        path: Some(text("/2")),
        headers: headers(&[("x-a", "2"), ("x-b", "3")]),
        message: Some(vec![0xff]),
        note: Some(text("order 18")),
        ..any("a.example")
    };
    assert_eq!(
        called(vec![other], vec![made("a.example", "/1")]),
        [
            difference("services.1.method", "GET", "POST"),
            difference("services.1.path", "/2", "/1"),
            difference("services.1.headers.x-a", "2", "1"),
            difference("services.1.headers.x-b", "3", "nothing"),
            difference("services.1.message", "1 bytes", "2 other bytes"),
            difference("services.1.note", "\"order 18\"", "\"order 17\""),
        ]
    );
}
