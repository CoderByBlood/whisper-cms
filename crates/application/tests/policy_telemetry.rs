//! The span, event, and metrics of `load_policy` and `authorize`, in a test binary of its own:
//! tracing caches whether a call site is wanted, and tests running at the same time without a
//! subscriber would otherwise race with the capture (docs/contributing/observability.md).

#[path = "it/support/mod.rs"]
mod support;

use std::path::Path;

use application::policy::{authorize, load_policy};
use domain::policy::{Action, IdentityId, Question, Resource};
use support::{abs, policy_files, policy_set};
use testkit::fakes::{FakeConfigurationFiles, FakePolicyEngine};

#[test]
fn loading_opens_one_span_with_its_outcome() {
    let repository = Path::new(abs("/site/repository"));
    let set = policy_set().unwrap();
    let (loaded, captured) = testkit::telemetry::capture(|metrics| {
        load_policy(
            &policy_files(&set),
            &FakePolicyEngine::default(),
            metrics,
            repository,
        )
    });
    let loaded = loaded.unwrap();
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.policy.load")
        .unwrap();
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("valid")
    );
    assert!(
        captured
            .events
            .iter()
            .any(|e| e.message == "reading policy")
    );
    assert_eq!(captured.metrics.len(), 1);

    let (_, captured) = testkit::telemetry::capture(|metrics| {
        load_policy(
            &FakeConfigurationFiles::default(),
            &FakePolicyEngine::default(),
            metrics,
            repository,
        )
    });
    let span = captured
        .spans
        .iter()
        .find(|s| s.name == "whisper.policy.load")
        .unwrap();
    assert_eq!(
        span.fields.get("outcome").map(String::as_str),
        Some("invalid")
    );

    let question = Question {
        identity: IdentityId::parse("admin:ana").unwrap(),
        action: Action::PolicyChange,
        resource: Resource::Site,
    };
    let (decision, captured) = testkit::telemetry::capture(|metrics| {
        authorize(&FakePolicyEngine::default(), metrics, &loaded, question)
    });
    assert!(decision.allowed());
    let event = captured
        .events
        .iter()
        .find(|e| e.message == "policy decision")
        .unwrap();
    for (field, value) in [
        ("identity", "admin:ana"),
        ("action", "policy.change"),
        ("outcome", "allow"),
        ("reason", "granted"),
        ("rule", "policy/roles.toml#administrator:policy.change"),
    ] {
        assert_eq!(
            event.fields.get(field).map(String::as_str),
            Some(value),
            "{field}"
        );
    }
    assert_eq!(
        event.fields.get("policy"),
        Some(&loaded.fingerprint.to_string())
    );
    // Display names are personal data: they never appear in telemetry.
    let emitted: Vec<&String> = captured
        .events
        .iter()
        .flat_map(|e| e.fields.values().chain([&e.message]))
        .collect();
    assert!(
        emitted.iter().all(|text| !text.contains("Ana Lima")),
        "{emitted:?}"
    );
    assert_eq!(captured.metrics.len(), 1);

    let denied = Question {
        identity: IdentityId::parse("admin:bo").unwrap(),
        action: Action::PolicyChange,
        resource: Resource::Site,
    };
    let (_, captured) = testkit::telemetry::capture(|metrics| {
        authorize(&FakePolicyEngine::default(), metrics, &loaded, denied)
    });
    let event = captured
        .events
        .iter()
        .find(|e| e.message == "policy decision")
        .unwrap();
    assert_eq!(event.fields.get("rule").map(String::as_str), Some("-"));
}
