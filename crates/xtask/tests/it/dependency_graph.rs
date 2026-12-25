//! Contract tests for `parse_banned_list`, `dependency_graph_findings`, and the `dependency-graph`
//! guardrail (contracts/xtask-lib.md, data-model.md *Workspace layout* and *Banned core crate
//! list*), using the fixture workspaces in `tests/fixtures`.

use crate::fixtures;

use std::path::Path;

use cargo_metadata::{Metadata, MetadataCommand};
use xtask::{
    BANNED_CORE_CRATES, Category, Finding, GuardrailName, Outcome, ProcessRunner, ToolError,
    ToolOutput, ToolRunner, check, dependency_graph_findings, parse_banned_list,
};

use fixtures::fixture;

fn metadata(name: &str, extra: &[&str]) -> Result<Metadata, String> {
    let args: Vec<&str> = ["metadata", "--format-version", "1", "--offline", "--locked"]
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
    let output = ProcessRunner
        .run("cargo", &args, &fixture(name))
        .map_err(|e| e.to_string())?;
    if output.success() {
        MetadataCommand::parse(&output.stdout).map_err(|e| e.to_string())
    } else {
        Err(output.combined())
    }
}

/// The findings for a fixture, as `(rule, location)` pairs, checked against the shipped list.
fn findings(name: &str) -> Result<Vec<(String, String)>, String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    Ok(dependency_graph_findings(&metadata(name, &[])?, &banned)
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect())
}

fn edge(location: &str) -> (String, String) {
    ("dependency-graph: disallowed edge".into(), location.into())
}

fn banned(path: &str) -> (String, String) {
    ("dependency-graph: banned core crate".into(), path.into())
}

#[test]
fn a_clean_workspace_has_no_findings() -> Result<(), String> {
    // `clean` includes dev-dependencies on testkit from an adapter and from the binary.
    assert_eq!(findings("clean")?, Vec::new());
    Ok(())
}

#[test]
fn each_disallowed_edge_is_reported_with_its_kind() -> Result<(), String> {
    let cases = [
        (
            "domain-depends-on-application",
            "domain -> application (normal dependency)",
        ),
        (
            "application-depends-on-testkit",
            "application -> testkit (normal dependency)",
        ),
        (
            "binary-depends-on-testkit",
            "whisper -> testkit (normal dependency)",
        ),
        ("depends-on-xtask", "whisper -> xtask (normal dependency)"),
        (
            "adapter-depends-on-adapter",
            "adapter-a -> adapter-b (normal dependency)",
        ),
        (
            "domain-dev-depends-on-application",
            "domain -> application (dev dependency)",
        ),
    ];
    for (name, location) in cases {
        assert_eq!(findings(name)?, vec![edge(location)], "{name}");
    }
    Ok(())
}

/// The guest SDKs run inside plugins and authors' tests, never in WhisperCMS: they depend on no
/// workspace crate, testkit included, and no workspace crate depends on them
/// (specs/024-extension-sdk/plan.md, Constitution Check row 3).
#[test]
fn the_sdk_crates_stand_apart_from_the_workspace() -> Result<(), String> {
    assert_eq!(
        findings("sdk-depends-on-workspace")?,
        vec![
            edge("whispercms -> domain (normal dependency)"),
            edge("whispercms-test -> testkit (dev dependency)"),
        ]
    );
    assert_eq!(
        findings("binary-depends-on-sdk")?,
        vec![edge("whisper -> whispercms (normal dependency)")]
    );
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    let message = dependency_graph_findings(&metadata("sdk-depends-on-workspace", &[])?, &banned)
        .into_iter()
        .map(|f| f.message)
        .next()
        .unwrap_or_default();
    assert!(
        message.contains("may include only: no workspace crate"),
        "{message}"
    );
    Ok(())
}

/// FR-016 of feature 06: an extension host is an adapter, so it can never reach the secrets
/// adapter; only the binary composes the two (specs/006-secrets-store research R8).
#[test]
fn an_extension_host_cannot_depend_on_the_secrets_adapter() -> Result<(), String> {
    assert_eq!(
        findings("extension-host-depends-on-secrets")?,
        vec![edge(
            "adapter-extensions -> adapter-secrets (normal dependency)"
        )]
    );
    Ok(())
}

#[test]
fn a_disallowed_edge_says_what_is_allowed() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    let messages: Vec<String> = [
        "domain-depends-on-application",
        "application-depends-on-testkit",
        "domain-dev-depends-on-application",
    ]
    .into_iter()
    .map(|name| metadata(name, &[]))
    .collect::<Result<Vec<_>, _>>()?
    .iter()
    .flat_map(|m| dependency_graph_findings(m, &banned))
    .map(|f| f.message)
    .collect();
    assert!(
        messages[0].contains("may include only: no workspace crate"),
        "{messages:?}"
    );
    assert!(
        messages[1].contains("may include only: domain ("),
        "{messages:?}"
    );
    assert!(
        messages[2].contains("may include only: testkit"),
        "{messages:?}"
    );
    Ok(())
}

#[test]
fn a_banned_crate_is_reported_with_the_path_from_each_core_crate() -> Result<(), String> {
    assert_eq!(
        findings("core-depends-on-banned")?,
        vec![
            banned("application -> domain -> tokio"),
            banned("domain -> tokio")
        ]
    );
    Ok(())
}

#[test]
fn a_banned_crate_reached_through_a_build_dependency_is_reported() -> Result<(), String> {
    assert_eq!(
        findings("core-reaches-banned-transitively")?,
        vec![banned("application -> helper -> hyper")]
    );
    Ok(())
}

#[test]
fn a_banned_finding_names_the_crate_and_its_category() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    let found =
        dependency_graph_findings(&metadata("core-reaches-banned-transitively", &[])?, &banned);
    let message = found.first().map_or("", |f| f.message.as_str());
    assert!(
        message.contains("application reaches hyper (framework)"),
        "{message}"
    );
    Ok(())
}

#[test]
fn a_crate_outside_the_layout_is_reported() -> Result<(), String> {
    assert_eq!(
        findings("crate-outside-layout")?,
        vec![(
            "dependency-graph: crate outside the layout".into(),
            "utilities".into()
        )]
    );
    Ok(())
}

#[test]
fn metadata_without_a_resolved_graph_is_a_finding() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    let found = dependency_graph_findings(&metadata("clean", &["--no-deps"])?, &banned);
    assert_eq!(found.len(), 1);
    assert!(
        found.iter().all(|f| f.message.contains("--no-deps")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn a_telemetry_backend_in_the_core_is_reported_with_its_category() -> Result<(), String> {
    assert_eq!(
        findings("core-depends-on-telemetry-backend")?,
        vec![banned("application -> tracing-subscriber")]
    );
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    let found = dependency_graph_findings(
        &metadata("core-depends-on-telemetry-backend", &[])?,
        &banned,
    );
    let message = found.first().map_or("", |f| f.message.as_str());
    assert!(
        message.contains("application reaches tracing-subscriber (telemetry-backend)"),
        "{message}"
    );
    Ok(())
}

#[test]
fn the_shipped_banned_list_bans_every_telemetry_backend() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    for name in [
        "tracing-subscriber",
        "opentelemetry_sdk",
        "opentelemetry-otlp",
        "tracing-opentelemetry",
    ] {
        assert_eq!(
            banned.category(name),
            Some(Category::TelemetryBackend),
            "{name}"
        );
    }
    assert_eq!(Category::ALL.len(), 11);
    Ok(())
}

#[test]
fn the_shipped_banned_list_bans_the_policy_evaluator() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    assert_eq!(
        banned.category("cedar-policy"),
        Some(Category::PolicyEngine)
    );
    Ok(())
}

#[test]
fn the_shipped_banned_list_bans_the_markup_libraries() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    for name in [
        "comrak",
        "pulldown-cmark",
        "markdown",
        "ammonia",
        "html5ever",
        "roxmltree",
    ] {
        assert_eq!(banned.category(name), Some(Category::Markup), "{name}");
    }
    Ok(())
}

#[test]
fn the_shipped_banned_list_bans_the_template_engine() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    assert_eq!(banned.category("minijinja"), Some(Category::TemplateEngine));
    Ok(())
}

#[test]
fn the_shipped_banned_list_is_valid() -> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    assert_eq!(banned.category("tokio"), Some(Category::AsyncRuntime));
    assert_eq!(banned.category("serde"), None);
    Ok(())
}

#[test]
fn every_category_parses_and_keeps_its_name() -> Result<(), String> {
    let names = [
        "async-runtime",
        "io",
        "framework",
        "storage-engine",
        "git",
        "wasm-runtime",
        "telemetry-backend",
        "policy-engine",
        "markup",
        "template-engine",
        "model-client",
    ];
    let text = names.iter().fold(String::new(), |text, c| {
        text + &format!("[[crate]]\nname = \"crate-{c}\"\ncategory = \"{c}\"\n")
    });
    let banned = parse_banned_list(&text).map_err(|f| format!("{f:?}"))?;
    for name in names {
        let category = banned.category(&format!("crate-{name}"));
        assert_eq!(category.map(Category::as_str), Some(name));
    }
    Ok(())
}

#[test]
fn an_invalid_banned_list_is_a_finding() {
    let cases = [
        "[[crate]\n",
        "[[crate]]\nname = \"x\"\ncategory = \"database\"\n",
        "[[crate]]\nname = \"x\"\n",
        "[[crate]]\nname = \"x\"\ncategory = \"io\"\nreason = \"extra\"\n",
    ];
    for text in cases {
        let error = parse_banned_list(text).expect_err(text);
        assert_eq!(error.len(), 1, "{text}");
    }
}

#[test]
fn a_crate_listed_twice_is_a_finding() {
    let text =
        "[[crate]]\nname = \"x\"\ncategory = \"io\"\n[[crate]]\nname = \"x\"\ncategory = \"git\"\n";
    let error = parse_banned_list(text).expect_err("duplicate");
    assert_eq!(
        error
            .iter()
            .map(|f| f.location.as_str())
            .collect::<Vec<_>>(),
        vec!["banned-core-crates.toml [[crate]] name = \"x\""]
    );
}

fn guardrail<R: ToolRunner>(name: &str, runner: &R) -> Outcome {
    check(&fixture(name), &[GuardrailName::DependencyGraph], runner)
        .results()
        .first()
        .map_or(Outcome::Passed, |r| r.outcome.clone())
}

#[test]
fn the_guardrail_passes_on_a_clean_workspace_and_fails_on_a_violation() {
    assert_eq!(guardrail("clean", &ProcessRunner), Outcome::Passed);
    assert!(matches!(
        guardrail("depends-on-xtask", &ProcessRunner),
        Outcome::Failed(_)
    ));
}

struct Answer(Result<ToolOutput, ToolError>);

impl ToolRunner for Answer {
    fn run(&self, _program: &str, _args: &[&str], _dir: &Path) -> Result<ToolOutput, ToolError> {
        self.0.clone()
    }
}

fn failure_message(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed(findings) => findings
            .iter()
            .map(|f: &Finding| f.message.clone())
            .collect(),
        other => format!("not a failure: {other:?}"),
    }
}

#[test]
fn the_guardrail_fails_when_cargo_metadata_cannot_run_or_fails() {
    let not_found = Answer(Err(ToolError::NotFound {
        program: "cargo".into(),
    }));
    let failed = Answer(Ok(ToolOutput {
        status: 101,
        stdout: String::new(),
        stderr: "error: failed to parse manifest".into(),
    }));
    let garbage = Answer(Ok(ToolOutput {
        status: 0,
        stdout: "not json".into(),
        stderr: String::new(),
    }));
    assert!(failure_message(&guardrail("clean", &not_found)).contains("cargo"));
    assert!(failure_message(&guardrail("clean", &failed)).contains("failed to parse manifest"));
    assert!(!failure_message(&guardrail("clean", &garbage)).starts_with("not a failure"));
}

#[test]
fn what_encrypts_for_visitors_stays_in_the_adapters() {
    let banned = parse_banned_list(BANNED_CORE_CRATES).unwrap();
    for name in ["rustls", "tokio-rustls", "instant-acme"] {
        assert_eq!(banned.category(name), Some(Category::Io), "{name}");
    }
}
