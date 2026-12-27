//! Testing a plugin that reads published content (specs/038-sitemaps-discovery contracts/sdk.md, *Test files*).

use std::collections::BTreeMap;

use domain::extension::trial::{
    EndpointSent, Expectation, Inputs, Outcome, Sent, Step, StepResult, Trial,
};
use domain::extension::{Capability, EventName, Need};
use testkit::fakes::FakeSandbox;
use testkit::packages::Package;

use crate::extension_trial::{Bench, sold};
use crate::served::Served;
use crate::support::packages::module;
use crate::themed::{damaged, now, post, site};

const SHOWN: &str = r#"{"shown":{},"text":true}"#;
const SOUP: &str = r#"{"item":"/2026/01/03/soup/"}"#;

fn files() -> [(&'static str, String); 2] {
    [
        ("content/posts/a.md", post("A", 2, "", "Hi\n")),
        ("content/posts/soup.md", post("Soup", 3, "", "Hot\n")),
    ]
}

fn example() -> Served {
    let files = files();
    site(&files.each_ref().map(|(path, text)| (*path, text.as_str())))
}

/// A plugin that hears of requests and an event of its own, and has an endpoint.
fn plugin() -> Package {
    Package::plugin("acme/seo", "1.0.0")
        .subscribing(&["request.received", "content.resolved", "response.answering"])
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::ObserveRequests, Need::Required)
        .requesting(Capability::ReadContent, Need::Required)
        .requesting(Capability::ServeEndpoints, Need::Required)
        .stating("[listens.\"acme/shop:sold\"]\nvalues = { product = \"text\" }\n[endpoints.newest]\nmethod = \"GET\"\npath = \"newest\"\n")
        .with("module.wasm", &module("reader"))
}

fn step(sent: Sent, shows: Option<&str>) -> Step {
    Step {
        shows: shows.map(str::to_owned),
        sent,
        services: Vec::new(),
        expect: Expectation::default(),
    }
}

fn event(name: EventName, shows: Option<&str>) -> Step {
    step(Sent::Event(Inputs::defaults(name)), shows)
}

fn endpoint() -> Step {
    let sent = EndpointSent {
        address: "/newest".to_owned(),
        method: "GET".to_owned(),
        headers: BTreeMap::new(),
        message: Vec::new(),
        signed: None,
    };
    step(Sent::Endpoint(sent), None)
}

/// What the plugin finds with [`SHOWN`] and [`SOUP`] in `one` step on `served`, or on none, and the result of the
/// step. One whose page is not there never holds.
fn found(served: Option<&Served>, one: Step) -> (Vec<String>, StepResult) {
    let sandbox = FakeSandbox::default().asking(&module("reader"), &[SHOWN, SOUP]);
    let bench = Bench::new(&plugin(), sandbox);
    let trial = Trial {
        name: "t".to_owned(),
        moment: Some(now()),
        steps: vec![one],
        ..Trial::default()
    };
    let mut reports = match served {
        Some(served) => bench.run_on(served, vec![trial]),
        None => bench.run(vec![trial]),
    };
    let step = reports.remove(0).steps.remove(0);
    assert_eq!(
        step.differences.is_empty(),
        step.result.outcome != Outcome::Fault
    );
    let result = step.result;
    // The start may look nothing up.
    let replies = bench.sandbox.replies().into_iter().flatten();
    (replies.collect(), result)
}

#[test]
fn a_plugin_reads_the_site_of_the_test() {
    let served = example();
    let page = Some("/2026/01/02/a/");
    for name in [EventName::ContentResolved, EventName::ResponseAnswering] {
        let (replies, result) = found(Some(&served), event(name, page));
        assert_eq!(result.outcome, Outcome::Completed, "{name:?}");
        assert!(replies[0].contains(r#""title":"A""#), "{replies:?}");
        assert!(replies[0].contains(r#""text":"Hi""#), "{replies:?}");
        assert!(replies[1].contains(r#""title":"Soup""#), "{replies:?}");
    }
    // Where the page shows no item, before anybody knows, and at an endpoint, none is shown.
    let others = [
        event(EventName::ContentResolved, None),
        event(EventName::RequestReceived, page),
        endpoint(),
    ];
    for one in others {
        let (replies, _) = found(Some(&served), one);
        assert_eq!(replies[0], "null");
        assert!(replies[1].contains(r#""title":"Soup""#), "{replies:?}");
    }
}

#[test]
fn a_plugin_reads_during_an_event_of_another() {
    let sent = sold("sold", EventName::ContentResolved);
    let (replies, _) = found(Some(&example()), step(sent, Some("/2026/01/03/soup/")));
    assert!(replies[0].contains(r#""title":"Soup""#), "{replies:?}");
}

#[test]
fn a_test_without_a_site_has_an_empty_one() {
    for one in [event(EventName::ContentResolved, None), endpoint()] {
        let (replies, _) = found(None, one);
        assert_eq!(replies, ["null", "null"]);
    }
    let asking = |lookup: &str| {
        let sandbox = FakeSandbox::default().asking(&module("reader"), &[lookup]);
        let bench = Bench::new(&plugin(), sandbox);
        let trial = Trial {
            name: "t".to_owned(),
            steps: vec![event(EventName::ContentResolved, None)],
            ..Trial::default()
        };
        let outcome = bench.run(vec![trial])[0].steps[0].result.outcome;
        let last = bench.sandbox.replies().pop();
        (outcome, last.and_then(Result::ok))
    };
    let listings = asking(r#"{"listings":true}"#);
    assert_eq!(listings, (Outcome::Completed, Some("[]".to_owned())));
    // What a server refuses is refused.
    for bad in ["{}", r#"{"item":"/a/","body":true}"#] {
        assert_eq!(asking(bad), (Outcome::Fault, None), "{bad}");
    }
}

#[test]
fn a_page_that_visitors_do_not_find_is_told() {
    for address in ["/no/", "/", "/%zz/"] {
        let one = event(EventName::ContentResolved, Some(address));
        let (replies, result) = found(Some(&example()), one);
        assert_eq!((replies.len(), result.outcome), (0, Outcome::Fault));
        let why = format!("visitors find no item at `{address}`, which `shows` names");
        assert_eq!(result.fault, Some(why));
    }
}

#[test]
fn a_site_that_cannot_be_read_is_told() {
    let mut served = example();
    served.index = damaged(&files(), "a");
    let page = Some("/2026/01/02/a/");
    let (_, unread) = found(Some(&served), event(EventName::ContentResolved, page));
    served.index = damaged(&files(), "soup");
    let (_, unread_by_it) = found(Some(&served), event(EventName::ContentResolved, page));
    let (_, asked) = found(Some(&served), endpoint());
    for result in [unread, unread_by_it, asked] {
        let reason = result.fault.unwrap_or_default();
        assert!(reason.starts_with("the site cannot be read: "), "{reason}");
    }
}
