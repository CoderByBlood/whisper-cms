//! Building `AssemblyScript` projects with the project's own compiler and Binaryen
//! (specs/024-extension-sdk research R5, R6, R11).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use adapter_toolchain::Compilers;
use application::extensions::{Toolchain, ToolchainError};
use domain::extension::EventName;
use domain::extension::project::{Built, Language};

use crate::support::{fixture, host_functions, shape, write};

fn compile(project: &Path) -> Result<Built, ToolchainError> {
    Compilers::new().compile(project, Language::AssemblyScript)
}

/// What the build said, when it did not build.
fn said(result: Result<Built, ToolchainError>) -> String {
    result.map_or_else(
        |error| error.to_string(),
        |built| format!("built {:?}", built.handled),
    )
}

fn system_temp() -> Result<tempfile::TempDir, String> {
    tempfile::tempdir().map_err(|error| error.to_string())
}

#[test]
fn settings_come_from_package_json() -> Result<(), String> {
    let compilers = Compilers::new();
    let optional = compilers
        .settings(
            &fixture("assemblyscript", "optional"),
            Language::AssemblyScript,
        )
        .map_err(|error| error.to_string())?;
    assert_eq!(optional.optional, ["log"]);
    assert_eq!(optional.name.as_deref(), Some("Optional"));
    let root = system_temp()?;
    write(root.path(), &[("package.json", "{\"version\": ")])?;
    let broken = compilers.settings(root.path(), Language::AssemblyScript);
    let reason = broken
        .err()
        .map_or_else(String::new, |error| error.to_string());
    assert!(reason.contains("is not JSON"), "{reason}");
    Ok(())
}

#[test]
fn a_plugin_compiles_through_the_generated_entry_without_a_start() -> Result<(), ToolchainError> {
    let project = fixture("assemblyscript", "two");
    let built = compile(&project)?;
    assert_eq!(
        built.handled,
        BTreeSet::from([EventName::RequestReceived, EventName::SystemStarted])
    );
    assert_eq!(built.host_interface.to_string(), "^0.3");
    let (imports, exports, start) = shape(&built.module);
    assert_eq!(imports, host_functions());
    assert_eq!(exports, ["memory", "whispercms_event"]);
    assert!(!start);
    let entry = fs::read_to_string(project.join("target/whispercms/entry.ts")).unwrap_or_default();
    assert!(
        entry.contains("handlers.systemStarted = plugin.systemStarted;"),
        "{entry}"
    );
    let again = compile(&project)?;
    assert_eq!(
        again.module, built.module,
        "the same project gives the same module"
    );
    let start = compile(&fixture("assemblyscript", "start"))?;
    assert_eq!(shape(&start.module).1, ["memory", "whispercms_start"]);
    let none = compile(&fixture("assemblyscript", "none"))?;
    assert_eq!(
        (none.handled, shape(&none.module).1),
        (BTreeSet::new(), vec!["memory".to_owned()])
    );
    Ok(())
}

#[test]
fn mistakes_are_refused_naming_them() {
    let unknown = said(compile(&fixture("assemblyscript", "broken-unknown-event")));
    assert!(
        unknown.starts_with("`assembly/index.ts` exports `requestRecieved`, which is not an event; the events are `requestReceived`, `contentResolved`,"),
        "{unknown}"
    );
    let top = said(compile(&fixture("assemblyscript", "top-level")));
    assert_eq!(
        top,
        "top-level code must not call the host; move it into a handler or `start`"
    );
    let wrong = said(compile(&fixture("assemblyscript", "broken-wrong-data")));
    assert!(
        wrong.contains("TS2322") && wrong.contains("plugin.requestReceived"),
        "{wrong}"
    );
    let twice = said(compile(&fixture("assemblyscript", "broken-twice")));
    assert!(
        twice.contains("TS2300") && twice.contains("requestReceived"),
        "{twice}"
    );
}

#[test]
fn missing_tools_are_named_with_how_to_install_them() -> Result<(), String> {
    let missing = Compilers::with_programs("cargo", "/no/such/node").compile(
        &fixture("assemblyscript", "hello"),
        Language::AssemblyScript,
    );
    assert_eq!(
        missing.err(),
        Some(ToolchainError::Missing {
            tool: "/no/such/node".to_owned(),
            install: "install Node.js 24 or later from https://nodejs.org".to_owned()
        })
    );
    let root = system_temp()?;
    let project = root.path().join("plugin");
    write(
        &project,
        &[("package.json", "{}"), ("assembly/index.ts", "")],
    )?;
    let tool = |result: Result<Built, ToolchainError>| match result {
        Err(ToolchainError::Missing { tool, .. }) => tool,
        other => said(other),
    };
    assert_eq!(tool(compile(&project)), "assemblyscript");
    write(
        root.path(),
        &[("node_modules/assemblyscript/bin/asc.js", "")],
    )?;
    assert_eq!(tool(compile(&project)), "binaryen");
    write(
        root.path(),
        &[("node_modules/binaryen/bin/wasm-ctor-eval", "")],
    )?;
    assert_eq!(tool(compile(&project)), "@whispercms/sdk");
    let sdk = "node_modules/@whispercms/sdk/package.json";
    write(
        root.path(),
        &[(
            sdk,
            "{\"whispercms\": {\"entryVersion\": 2, \"hostInterface\": \"^0.3\"}}",
        )],
    )?;
    let unknown = said(compile(&project));
    assert!(
        unknown.contains("which writes entry version 1"),
        "{unknown}"
    );
    Ok(())
}
