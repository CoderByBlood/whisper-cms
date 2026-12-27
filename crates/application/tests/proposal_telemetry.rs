//! What proposals write to the log, traces, and counts, without any of their values
//! (specs/026-plugin-response-proposals FR-030, contracts/library-api.md *Telemetry*). In a binary of
//! its own, as it captures the telemetry of its thread.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::content::Asked;
use application::extensions::{
    AnswerFacts, EventBus, LoadPorts, LookupRefusal, NoReading, Reading, RequestFacts,
    RequestPhases, load_installed,
};
use application::index::IndexError;
use application::proposals::Made;
use domain::extension::{Capability, HostCall, Need, PluginOrder};
use domain::policy::Grants;
use domain::proposal::AcceptanceRules;
use domain::repository::CommitId;
use testkit::fakes::{
    FakeExtensionStates, FakeMetrics, FakePackageFiles, FakeSandbox, proposing, site_page,
};
use testkit::packages::{Package, modules};
use testkit::telemetry::{Captured, capture};

#[path = "it/support/mod.rs"]
mod support;

use support::packages::{Shop, extension, module, policy, signed};

/// What is in the request and in every proposal, and must be in no telemetry.
const SECRET: &str = "secret";

/// What `requests` requests write, when a plugin makes `proposals` for each.
fn captured(proposals: &[&str], requests: usize) -> Captured {
    captured_of(FakeSandbox::default(), &NoReading, proposals, requests)
}

/// The same, when `sandbox` runs the plugin and it reads `reading`.
fn captured_of(
    sandbox: FakeSandbox,
    reading: &impl Reading,
    proposals: &[&str],
    requests: usize,
) -> Captured {
    let id = "acme/a";
    let package = Package::plugin(id, "1.0.0")
        .subscribing(&["request.received"])
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Required)
        .requesting(Capability::ProposeResponses, Need::Required)
        .requesting(Capability::ReadContent, Need::Optional)
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .with("module.wasm", &module(id));
    let folder = Path::new("/x").join(id);
    let mut shop = Shop::new(signed(package).add_to(FakePackageFiles::default(), &folder));
    shop.modules = shop.modules.shaping(&module(id), modules::echoing_shape());
    let all = vec![
        Capability::Log,
        Capability::ObserveRequests,
        Capability::ProposeResponses,
        Capability::ReadContent,
    ];
    let policy = policy(&[("acme", &[1])])
        .with_grants(vec![Grants::new(extension(id), all).unwrap()])
        .unwrap();
    let ports = LoadPorts {
        check: shop.ports(),
        sandbox: &FakeSandbox::default(),
    };
    let loaded = load_installed(
        &ports,
        Path::new("/x"),
        &policy,
        (None, &PluginOrder::default()),
    )
    .without_templates();
    let calls: Vec<_> = proposals
        .iter()
        .map(|json| (HostCall::ResponsePropose, *json))
        .collect();
    let bus = EventBus::new(
        sandbox.proposing(&module(id), &calls),
        FakeExtensionStates::default(),
        FakeMetrics::default(),
        loaded,
        CommitId::parse(&"ab".repeat(20)).unwrap(),
        proposing("https://example.com/", Some(AcceptanceRules::default())).unwrap(),
    );
    let facts = || {
        let request = RequestFacts {
            method: "GET".to_owned(),
            path: format!("/{SECRET}/"),
            query: None,
            headers: Vec::new(),
        };
        (request, None)
    };
    let ((), mut captured) = capture(|_| {
        for _ in 0..requests {
            let (proposed, _) = bus.propose(bus.observe(None, facts), reading);
            let page = || site_page("<head></head><body></body>");
            let answer = |_: &_| AnswerFacts {
                status: 200,
                headers: Vec::new(),
            };
            let (answered, mut page) = bus.answer(proposed, page, answer, reading);
            let _ = bus.apply(answered, Made::Page(&mut page));
        }
    });
    captured.metrics = bus.metrics().recorded();
    captured
}

/// The counters `name`, as their labels' values and what was added.
fn counted(captured: &Captured, name: &str) -> Vec<(Vec<&'static str>, f64)> {
    let all = captured.metrics.iter().filter(|one| one.name == name);
    all.map(|one| {
        (
            one.labels.iter().map(|(_, value)| *value).collect(),
            one.value,
        )
    })
    .collect()
}

#[test]
fn proposals_are_counted_and_traced_without_their_values() {
    let captured = captured(
        &[
            r#"{"header":["x-robots-tag","secret"]}"#,
            r#"{"header":["x-robots-tag","secret"]}"#,
            r#"{"insert":"body-end","html":"secret"}"#,
            r#"{"insert":"body-end","html":"<secret>"}"#,
            r#"{"redirect":"https://secret.example/"}"#,
            r#"{"redirect":"//secret.example/"}"#,
        ],
        2,
    );
    let each = [
        (vec!["header", "applied"], 1.0),
        (vec!["header", "conflict"], 1.0),
        (vec!["html", "applied"], 1.0),
    ];
    let counts = counted(&captured, "whisper.proposals");
    assert_eq!(counts, [each.clone(), each].concat());
    let refused = [(vec!["address"], 2.0), (vec!["markup"], 1.0)];
    let counts = counted(&captured, "whisper.proposals.refused");
    assert_eq!(counts, [refused.clone(), refused].concat());

    let spans = captured.spans.iter();
    let applied: Vec<_> = spans
        .filter(|span| span.name == "whisper.proposals.apply")
        .map(|span| span.fields.get("applied").unwrap().as_str())
        .collect();
    assert_eq!(applied, ["2", "2"]);

    // Once for both requests, with each reason.
    let events = captured.events.iter();
    let warnings: Vec<_> = events
        .filter(|event| event.fields.contains_key("reason"))
        .map(|event| {
            let field = |name: &str| event.fields.get(name).unwrap().as_str();
            (field("extension"), field("reason"), field("times"))
        })
        .collect();
    assert_eq!(
        warnings,
        [("acme/a", "address", "2"), ("acme/a", "markup", "1")]
    );
    assert!(!format!("{captured:?}").contains(SECRET));
}

#[test]
fn a_request_without_proposals_is_as_before() {
    let captured = captured(&[], 1);
    assert_eq!(counted(&captured, "whisper.proposals"), []);
    let mut spans = captured.spans.iter();
    assert!(spans.all(|span| span.name != "whisper.proposals.apply"));
}

/// A site that cannot be read.
struct Unreadable;

impl Reading for Unreadable {
    fn look_up(&self, _: &[u8], _: bool, asked: &mut Asked) -> Result<String, LookupRefusal> {
        let error = IndexError::Damaged {
            reason: "the disk is gone".to_owned(),
        };
        asked.fail(error.into());
        Ok("null".to_owned())
    }
}

#[test]
fn a_site_that_a_plugin_cannot_read_is_told_with_the_reason() {
    let sandbox = FakeSandbox::default().asking(&module("acme/a"), &[r#"{"item":"/secret/"}"#]);
    let captured = captured_of(sandbox, &Unreadable, &[], 1);
    let mut events = captured.events.iter();
    let told = events.find(|event| {
        event
            .message
            .contains("the site could not be read for an extension")
    });
    let told = &told.unwrap().fields;
    assert_eq!(told["extension"], "acme/a");
    assert_eq!(told["event"], "request.received");
    assert!(told["reason"].contains("the disk is gone"), "{told:?}");
    assert!(!format!("{captured:?}").contains(SECRET));
}
