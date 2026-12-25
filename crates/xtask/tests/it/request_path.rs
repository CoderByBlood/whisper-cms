//! Contract tests for the rules that keep models out of the request path (specs/018-server-runtime
//! research R13, FR-025): `parse_request_path`, `request_path_graph_findings`,
//! `request_path_source_findings`, `unmatched_request_path_names`, and the two guardrails that use
//! them.

use cargo_metadata::{Metadata, MetadataCommand};
use xtask::{
    BANNED_CORE_CRATES, Category, GuardrailName, Outcome, ProcessRunner, REQUEST_PATH, SourceFile,
    ToolRunner, check, parse_banned_list, parse_request_path, request_path_graph_findings,
    request_path_source_findings, unmatched_request_path_names,
};

use crate::fixtures::fixture;
use crate::temp::temp_workspace;

const SERVING: &str = "crates/application/src/serving.rs";

/// The findings for sources as `(location, message)` pairs, checked against the shipped file.
fn source_findings(files: &[(&str, &str)]) -> Result<Vec<(String, String)>, String> {
    let path = parse_request_path(REQUEST_PATH).map_err(|f| format!("{f:?}"))?;
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(path, text)| SourceFile::new(*path, *text))
        .collect();
    Ok(request_path_source_findings(&sources, &path)
        .into_iter()
        .map(|f| (f.location, f.message))
        .collect())
}

fn metadata(name: &str, extra: &[&str]) -> Result<Metadata, String> {
    let args = [
        &["metadata", "--format-version", "1", "--offline", "--locked"],
        extra,
    ]
    .concat();
    let output = ProcessRunner
        .run("cargo", &args, &fixture(name))
        .map_err(|e| e.to_string())?;
    MetadataCommand::parse(&output.stdout).map_err(|e| format!("{e}: {}", output.combined()))
}

fn ways(name: &str, extra: &[&str]) -> Result<Vec<String>, String> {
    let path = parse_request_path(REQUEST_PATH).map_err(|f| format!("{f:?}"))?;
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    Ok(
        request_path_graph_findings(&metadata(name, extra)?, &path, &banned)
            .into_iter()
            .map(|f| f.location)
            .collect(),
    )
}

#[test]
fn a_crate_of_the_request_path_that_reaches_a_model_is_a_finding_with_its_way() -> Result<(), String>
{
    assert_eq!(
        ways("request-path-reaches-model", &[])?,
        vec![
            "adapter-cache -> adapter-models",
            "adapter-cache -> adapter-models -> async-openai",
            "adapter-http -> assistant -> async-openai",
        ],
        "the program itself may reach one"
    );
    assert_eq!(ways("clean", &[])?, Vec::<String>::new());
    assert_eq!(
        ways("request-path-reaches-model", &["--no-deps"])?,
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn the_shipped_lists_name_the_clients_for_models_and_the_places_of_the_gateway()
-> Result<(), String> {
    let banned = parse_banned_list(BANNED_CORE_CRATES).map_err(|f| format!("{f:?}"))?;
    for name in ["async-openai", "ollama-rs", "genai", "candle-core"] {
        assert_eq!(banned.category(name), Some(Category::ModelClient), "{name}");
    }
    let path = parse_request_path(REQUEST_PATH).map_err(|f| format!("{f:?}"))?;
    assert!(path.gateway_modules.contains("application::models"));
    assert!(path.gateway_crates.contains("adapter-models"));
    for name in [
        "domain",
        "application",
        "adapter-http",
        "adapter-outbound",
        "adapter-sandbox",
    ] {
        assert!(path.crates.contains(name), "{name}");
    }
    for name in [
        "application::extensions::emitting",
        "application::extensions::endpoints",
        "application::extensions::outbound",
        "application::extensions::waits",
        "application::feeds",
        "application::proposals",
        "application::serving",
        "application::themes",
    ] {
        assert!(path.roots.contains(name), "{name}");
    }
    Ok(())
}

#[test]
fn every_way_of_naming_the_gateway_from_the_request_path_is_a_finding() -> Result<(), String> {
    let forms = [
        "use crate::models;",
        "use crate::models::ask;",
        "use crate::{index, models::ask};",
        "use crate::models::{self, ask};",
        "use crate::models as helper;",
        "use super::models::*;",
        "use application::models::ask;",
        "fn f() { crate::models::ask() }",
        "fn f() { self::super::models::ask() }",
        "fn f(x: &impl crate::models::Gateway) {}",
        "fn f() { assert!(crate::models::ask()) }",
        "fn f() { let x = vec![1: 2, (crate::models::ask(), 3)]; }",
        "use crate as app; fn f() { app::models::ask() }",
        "use crate as app; use app::models as m; fn f() { m::ask() }",
        "use crate::*; fn f() { models::ask() }",
        "mod inner { use crate::models; }",
        "mod inner { fn f() { super::super::models::ask() } }",
    ];
    for form in forms {
        let found = source_findings(&[(SERVING, &format!("//! Docs.\n\n{form}\n"))])?;
        assert_eq!(found.len(), 1, "{form}: {found:?}");
        assert_eq!(found[0].0, format!("{SERVING}:3"), "{form}");
        assert!(found[0].1.contains("application::models"), "{form}");
    }
    Ok(())
}

#[test]
fn a_way_through_other_modules_and_crates_is_a_finding_that_names_it() -> Result<(), String> {
    let found = source_findings(&[
        (SERVING, "use crate::index::find;\n"),
        (
            "crates/application/src/index/mod.rs",
            "pub use self::rank::find;\nmod rank;\n",
        ),
        (
            "crates/application/src/index/rank.rs",
            "\npub fn find() { crate::models::ask() }\n",
        ),
        (
            "crates/application/src/models.rs",
            "pub mod local;\npub fn ask() { local::ask() }\n",
        ),
        (
            "crates/application/src/models/local.rs",
            "pub fn ask() { super::ask() }\n",
        ),
    ])?;
    assert_eq!(found[0].0, "crates/application/src/index/rank.rs:2");
    assert!(
        found[0].1.contains(
            "application::serving -> application::index -> application::index::rank -> \
             application::models"
        ),
        "{found:?}"
    );

    for (path, text) in [
        (
            "crates/adapter-http/src/server.rs",
            "use application::models::ask;\n",
        ),
        (
            "crates/application/src/serving/answer.rs",
            "use crate::models::ask;\n",
        ),
        (
            "crates/adapter-cache/src/lib.rs",
            "use application as app;\nfn f() { app::models::ask() }\n",
        ),
    ] {
        assert_eq!(source_findings(&[(path, text)])?.len(), 1, "{path}");
    }
    Ok(())
}

#[test]
fn what_the_request_path_does_not_use_may_use_the_gateway() -> Result<(), String> {
    let found = source_findings(&[
        (
            SERVING,
            "use crate::index;\nuse std::collections::*;\n/// Not `crate::models`.\nfn f(models: u8) \
             -> u8 { index::find(models) }\n",
        ),
        ("crates/application/src/index.rs", "pub fn find() {}\n"),
        (
            "crates/application/src/lib.rs",
            "pub mod index;\npub mod models;\npub mod serving;\n",
        ),
        (
            "crates/application/src/alt_text.rs",
            "use crate::{index, models};\n",
        ),
        ("crates/application/src/models.rs", "pub fn ask() {}\n"),
        // Not library code, or not read at all.
        (
            "crates/application/tests/it/serving.rs",
            "use application::models::ask;\n",
        ),
        (
            "crates/adapter-http/src/broken.rs",
            "use application::models",
        ),
    ])?;
    assert_eq!(found, Vec::new());
    Ok(())
}

#[test]
fn a_name_that_matches_nothing_is_a_finding() -> Result<(), String> {
    let path = parse_request_path(
        "crates = [\"application\", \"adapter-web\"]\nroots = [\"application::serving\", \
         \"application::answers\", \"adapter_web\"]\ngateway_modules = [\"application::models\"]\n\
         gateway_crates = [\"adapter-models\"]\n",
    )
    .map_err(|f| format!("{f:?}"))?;
    let found: Vec<String> =
        unmatched_request_path_names(&[SourceFile::new(SERVING, "//! Docs.\n")], &path)
            .into_iter()
            .map(|f| f.location)
            .collect();
    assert_eq!(
        found,
        vec![
            "crates/xtask/request-path.toml: adapter-web",
            "crates/xtask/request-path.toml: adapter_web",
            "crates/xtask/request-path.toml: application::answers",
        ],
        "the gateway need not exist yet"
    );
    Ok(())
}

#[test]
fn an_invalid_file_is_a_finding() {
    for text in [
        "crates = [",
        "crates = []\nroots = []\ngateway_modules = []\n",
        "crates = []\nroots = []\ngateway_modules = []\ngateway_crates = []\nallow = []\n",
    ] {
        assert_eq!(parse_request_path(text).expect_err(text).len(), 1, "{text}");
    }
}

fn outcome(root: &std::path::Path, name: GuardrailName) -> Outcome {
    check(root, &[name], &ProcessRunner)
        .results()
        .first()
        .map_or(Outcome::Passed, |r| r.outcome.clone())
}

fn locations(outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Failed(findings) => findings.iter().map(|f| f.location.clone()).collect(),
        other => vec![format!("not a failure: {other:?}")],
    }
}

#[test]
fn both_guardrails_apply_the_rules() -> Result<(), String> {
    let found = outcome(
        &fixture("request-path-reaches-model"),
        GuardrailName::DependencyGraph,
    );
    assert!(
        locations(&found).contains(&"adapter-http -> assistant -> async-openai".to_owned()),
        "{found:?}"
    );

    let root = temp_workspace(
        "request-path-source",
        &[(SERVING, b"use crate::models::ask;\n")],
    )?;
    let found = outcome(&root, GuardrailName::SourceRules);
    assert_eq!(locations(&found), vec![format!("{SERVING}:1")]);
    Ok(())
}

#[test]
fn a_workspace_with_its_own_file_is_checked_for_names_that_match_nothing() -> Result<(), String> {
    let file = "crates/xtask/request-path.toml";
    let root = temp_workspace(
        "request-path-names",
        &[
            (SERVING, b"//! Docs.\n"),
            (
                file,
                b"crates = [\"gone\"]\nroots = []\ngateway_modules = []\ngateway_crates = []\n",
            ),
        ],
    )?;
    let found = outcome(&root, GuardrailName::SourceRules);
    assert_eq!(locations(&found), vec![format!("{file}: gone")]);

    let root = temp_workspace("request-path-broken", &[(file, b"crates = [")])?;
    for name in [GuardrailName::SourceRules, GuardrailName::DependencyGraph] {
        let found = outcome(&root, name);
        assert_eq!(locations(&found), vec!["request-path.toml"], "{name:?}");
    }
    Ok(())
}
