//! The harness decides as a server does (specs/024-extension-sdk SC-005, FR-015): for each way a
//! server stops or denies an invocation, the same fixture, event, and grants give the same outcome
//! through `whisper extension test` and through `whisper serve`, in each language.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test fails by panicking"
)]

use serde_json::Value;
use testkit::http::ask;

use crate::events::{CTRL_C, serving};
use crate::extensions::Shop;
use crate::sdk::{LANGUAGES, build, fixture, test_report, tests_project};
use crate::sdk_serve::{BOTH, said_by, site};
use crate::serving::late;
use crate::site::arg;

/// The steps of the one test of `whisper extension test` on `fixture` of `language`, whose test
/// grants `grants` and sends `steps`, each the text of a `[[test.step]]`.
fn tested(language: &str, name: &str, grants: &[&str], steps: &[&str]) -> Vec<Value> {
    let shop = Shop::new();
    build(&shop, &fixture(language, name), "package", 0);
    let grants: Vec<String> = grants.iter().map(|one| format!("\"{one}\"")).collect();
    let steps: Vec<String> = steps
        .iter()
        .map(|step| format!("\n[[test.step]]\n{step}\n"))
        .collect();
    let text = format!(
        "format = 1\n\n[[test]]\nname = \"t\"\ngrants = [{}]\n{}",
        grants.join(", "),
        steps.concat()
    );
    let project = tests_project(&shop, "project", &[("t.toml", &text)]);
    let package = arg(&shop.work().join("package"));
    let report = test_report(&shop, &[&arg(&project), "--package", &package], 0);
    report["files"][0]["tests"][0]["steps"]
        .as_array()
        .unwrap()
        .clone()
}

/// What `whisper serve` showed for a site with `name` of `language`, granted `grants`, asked for
/// each of `paths` in turn, then stopped.
fn served(language: &str, name: &str, grants: &[&str], paths: &[&str]) -> String {
    let site = site(language, &[name], &[(name, grants)]);
    let (mut terminal, address) = serving(&site);
    for path in paths {
        ask(address, "GET", path, &[]).unwrap();
    }
    terminal.type_keys(CTRL_C);
    terminal.wait_for("stopped");
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
    shown
}

const REQUEST: &str = "send = \"request.received\"\npath = \"/x\"";
const FAILED: &str = "an invocation of an extension failed";

/// The line of `shown` that contains `wanted`.
fn line<'a>(shown: &'a str, wanted: &str) -> &'a str {
    shown
        .lines()
        .find(|line| line.contains(wanted))
        .unwrap_or_else(|| panic!("no {wanted:?} in {shown}"))
}

#[test]
fn a_capability_that_is_not_granted_is_denied() {
    for language in LANGUAGES {
        let grants = &["observe-requests"];
        let steps = tested(language, "optional", grants, &[REQUEST]);
        assert_eq!(steps[0]["outcome"], "completed", "{language}");
        assert_eq!(steps[0]["denied"]["log"], 1, "{language}");
        let shown = served(language, "optional", grants, &["/x"]);
        let denied = line(&shown, "was denied a capability");
        assert!(denied.contains("capability=\"log\""), "{denied}");
        assert!(denied.contains("times=1"), "{denied}");
        assert!(!shown.contains(FAILED), "{language}: {shown}");
    }
}

#[test]
fn a_call_out_of_its_phase_is_refused_and_counted() {
    for language in LANGUAGES {
        let steps = tested(language, "out-of-phase", BOTH, &[REQUEST]);
        assert_eq!(steps[0]["send"], "start", "{language}");
        assert_eq!(steps[0]["out_of_phase"]["events.read"], 1, "{language}");
        let shown = served(language, "out-of-phase", BOTH, &["/x"]);
        let refused = line(&shown, "a call that its phase does not allow");
        assert!(refused.contains("call=\"events.read\""), "{refused}");
        let start = said_by(&shown, "fixtures/out-of-phase");
        assert_eq!(
            start.first(),
            steps[0]["lines"][0]["text"]
                .as_str()
                .map(str::to_owned)
                .as_ref()
        );
    }
}

/// The reason of the first failed invocation that `shown` shows, and its outcome.
fn failure(shown: &str) -> (String, String) {
    let failed = line(shown, FAILED);
    let field = |name: &str| {
        let (_, rest) = failed.split_once(&format!("{name}=\"")).unwrap();
        rest.split_once('"').unwrap().0.to_owned()
    };
    (field("outcome"), field("reason"))
}

/// The fixture `name` of `language` fails with the same reason in the harness and in a server.
/// Each fixture has a test of its own, as the builds take a while.
fn same_fault(language: &str, name: &str) {
    let steps = tested(language, name, BOTH, &[REQUEST]);
    let shown = served(language, name, BOTH, &["/x"]);
    let (outcome, reason) = failure(&shown);
    assert_eq!(steps[0]["outcome"], outcome.as_str(), "{language} {name}");
    assert!(
        reason.ends_with(steps[0]["fault"].as_str().unwrap()),
        "{language} {name}: {reason}"
    );
    let said = said_by(&shown, &format!("fixtures/{name}"));
    let lines: Vec<String> = steps[0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(said, lines, "{language} {name}");
}

#[test]
fn a_panic_in_rust_is_a_fault_with_the_same_reason() {
    same_fault("rust", "panics");
}

#[test]
fn a_throw_in_assemblyscript_is_a_fault_with_the_same_reason() {
    same_fault("assemblyscript", "throws");
}

#[test]
fn too_much_memory_in_rust_is_a_fault_with_the_same_reason() {
    same_fault("rust", "memory");
}

#[test]
fn too_much_memory_in_assemblyscript_is_a_fault_with_the_same_reason() {
    same_fault("assemblyscript", "memory");
}

#[test]
fn a_handler_that_never_ends_is_over_its_budget() {
    let over = ["out-of-work", "out-of-time", "overdue"];
    for language in LANGUAGES {
        let steps = tested(language, "forever", BOTH, &[REQUEST]);
        let outcome = steps[0]["outcome"].as_str().unwrap();
        assert!(over.contains(&outcome), "{language}: {outcome}");
        // Which limit comes first depends on the machine, for a server as for the harness.
        let (served, _) = failure(&served(language, "forever", BOTH, &["/x"]));
        assert!(over.contains(&served.as_str()), "{language}: {served}");
    }
}

#[test]
fn a_required_capability_that_is_not_granted_leaves_the_plugin_out() {
    for language in LANGUAGES {
        let grants = &["observe-requests"];
        let steps = tested(language, "hello", grants, &[REQUEST]);
        assert_eq!(steps[0]["outcome"], "not-loaded", "{language}");
        let shown = served(language, "hello", grants, &["/x"]);
        let warning = line(
            &shown,
            "the extension extensions/fixtures/hello is not loaded",
        );
        assert!(warning.ends_with("(capability-not-granted)"), "{warning}");
        assert_eq!(said_by(&shown, "fixtures/hello"), Vec::<String>::new());
    }
}

#[test]
fn an_event_without_a_subscription_does_not_reach_the_plugin() {
    for language in LANGUAGES {
        let content = "send = \"content.resolved\"\nkind = \"page\"\naddress = \"/about/\"";
        let steps = tested(language, "hello", BOTH, &[content]);
        assert_eq!(steps[0]["outcome"], "not-subscribed", "{language}");
        // A page resolves its content: `hello` hears only the request.
        let shown = served(language, "hello", BOTH, &["/about/"]);
        assert_eq!(said_by(&shown, "fixtures/hello"), ["/about/"], "{language}");
        assert!(!shown.contains(FAILED), "{language}: {shown}");
    }
}

#[test]
fn a_plugin_that_keeps_failing_is_quarantined() {
    for language in LANGUAGES {
        let failing = if language == "rust" {
            "panics"
        } else {
            "throws"
        };
        let steps = tested(language, failing, BOTH, &[REQUEST; 6]);
        let outcomes: Vec<&str> = steps
            .iter()
            .map(|step| step["outcome"].as_str().unwrap())
            .collect();
        assert_eq!(
            outcomes,
            ["fault", "fault", "fault", "fault", "fault", "quarantined"],
            "{language}"
        );
        let shown = served(language, failing, BOTH, &["/x"; 6]);
        assert_eq!(shown.matches(FAILED).count(), 5, "{language}: {shown}");
        line(&shown, "an extension is in quarantine");
    }
}

/// Tests ask again after a call that a busy computer kept from its end, whichever limit ended it.
#[test]
fn a_call_that_was_late_is_known_by_either_limit() {
    let log = |outcome| format!("called outcome=\"{outcome}\" plugin=\"a/b\"\n");
    assert_eq!(late(&(log("out-of-time") + &log("overdue"))), 2);
    for other in ["completed", "fault", "out-of-work", "used-up", "busy"] {
        assert_eq!(late(&log(other)), 0, "{other}");
    }
}
