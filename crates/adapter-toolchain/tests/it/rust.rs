//! Building Rust projects with `cargo` (specs/024-extension-sdk research R2, R11, R20).

use std::collections::BTreeSet;
use std::path::Path;

use adapter_toolchain::Compilers;
use application::extensions::{RawSettings, Toolchain, ToolchainError};
use domain::extension::EventName;
use domain::extension::project::{Built, Language};

use crate::support::{fixture, host_functions, scratch, shape, write};

fn compile(project: &Path) -> Result<Built, ToolchainError> {
    Compilers::new().compile(project, Language::Rust)
}

fn output(result: Result<Built, ToolchainError>) -> String {
    match result {
        Err(ToolchainError::Failed { output }) => output,
        other => format!("not a failure: {:?}", other.map(|built| built.handled)),
    }
}

/// A package of its own workspace in `root`, with `manifest` after its `[package]` table, and
/// `source` as its `src/lib.rs`.
fn package(root: &Path, manifest: &str, source: &str) -> Result<(), String> {
    let cargo = format!(
        "[package]\nname = \"scratch\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{manifest}\n\
         [workspace]\n"
    );
    let lock = "version = 4\n\n[[package]]\nname = \"scratch\"\nversion = \"0.1.0\"\n";
    write(
        root,
        &[
            ("Cargo.toml", &cargo),
            ("Cargo.lock", lock),
            ("src/lib.rs", source),
        ],
    )
}

#[test]
fn settings_come_from_the_cargo_manifest() -> Result<(), ToolchainError> {
    let compilers = Compilers::default();
    let optional = compilers.settings(&fixture("rust", "optional"), Language::Rust)?;
    assert_eq!(optional.optional, ["log"]);
    assert_eq!(optional.id.as_deref(), Some("fixtures/optional"));
    let root = scratch().map_err(|reason| ToolchainError::Refused { reason })?;
    let odd = "description = \"Odd.\"\n[package.metadata.whispercms]\nid = 5\noptional = 7\n";
    package(root.path(), odd, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(
        settings,
        RawSettings {
            id: Some("5".to_owned()),
            version: Some("0.1.0".to_owned()),
            description: Some("Odd.".to_owned()),
            optional: vec!["7".to_owned()],
            ..RawSettings::default()
        },
        "a value of another type is shown as it is, for the check of settings to refuse"
    );
    let listed = "[package.metadata.whispercms]\noptional = [1, \"log\"]\n";
    package(root.path(), listed, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.optional, ["1", "log"]);
    assert_eq!(settings.id, None);
    let ruled = "[package.metadata.whispercms]\nscripts = [\"https://a.example/\"]\n\
                 accepts = { scripts = false, status = 1 }\n";
    package(root.path(), ruled, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.scripts, ["https://a.example/"]);
    let accepts = [
        ("scripts".to_owned(), Some(false)),
        ("status".to_owned(), None),
    ];
    assert_eq!(settings.accepts, accepts);
    let unruled = "[package.metadata.whispercms]\naccepts = true\n";
    package(root.path(), unruled, "").map_err(|reason| ToolchainError::Refused { reason })?;
    let settings = compilers.settings(root.path(), Language::Rust)?;
    assert_eq!(settings.accepts, [("true".to_owned(), None)]);
    Ok(())
}

#[test]
fn a_plugin_compiles_to_a_module_that_the_host_accepts() -> Result<(), ToolchainError> {
    let built = compile(&fixture("rust", "two"))?;
    assert_eq!(
        built.handled,
        BTreeSet::from([EventName::RequestReceived, EventName::SystemStarted])
    );
    assert_eq!(built.host_interface.to_string(), "^0.3");
    let (imports, exports, start) = shape(&built.module);
    assert_eq!(imports, host_functions());
    assert_eq!(exports, ["memory", "whispercms_event"]);
    assert!(!start);
    let again = compile(&fixture("rust", "two"))?;
    assert_eq!(
        again.module, built.module,
        "the same project gives the same module"
    );
    let none = compile(&fixture("rust", "none"))?;
    assert_eq!(none.handled, BTreeSet::new());
    assert_eq!(shape(&none.module).1, ["memory"]);
    let start = compile(&fixture("rust", "start"))?;
    assert_eq!(shape(&start.module).1, ["memory", "whispercms_start"]);
    Ok(())
}

#[test]
fn a_mistake_in_the_table_of_handlers_is_the_compilers_error_naming_it() {
    for (project, words) in [
        ("broken-unknown-event", ["E0560", "request_recieved"]),
        ("broken-wrong-data", ["E0308", "on_request"]),
        ("broken-twice", ["E0062", "request_received"]),
    ] {
        let said = output(compile(&fixture("rust", project)));
        for word in words {
            assert!(said.contains(word), "{project}: {said}");
        }
    }
}

#[test]
fn what_cannot_be_built_is_said() -> Result<(), String> {
    let missing = Compilers::with_programs("/no/such/cargo", "node")
        .settings(&fixture("rust", "hello"), Language::Rust);
    assert_eq!(
        missing,
        Err(ToolchainError::Missing {
            tool: "/no/such/cargo".to_owned(),
            install: "install Rust from https://rustup.rs".to_owned()
        })
    );
    let workspace = compile(&fixture("rust", ""));
    let refused = |result: &Result<Built, ToolchainError>, words: &str| match result {
        Err(ToolchainError::Refused { reason }) => reason.contains(words),
        _ => false,
    };
    assert!(
        refused(&workspace, "is a workspace"),
        "{:?}",
        workspace.err()
    );
    let root = scratch()?;
    package(root.path(), "", "")?;
    let rlib = compile(root.path());
    assert!(refused(&rlib, "must make a `cdylib`"), "{:?}", rlib.err());
    package(root.path(), "[lib]\ncrate-type = [\"cdylib\"]\n", "")?;
    let plain = compile(root.path());
    assert!(
        refused(&plain, "not built with the WhisperCMS SDK"),
        "{:?}",
        plain.err()
    );
    write(
        root.path(),
        &[(
            ".cargo/config.toml",
            "[target.wasm32-unknown-unknown]\nrustflags = [\"--sysroot=/no/such/sysroot\"]\n",
        )],
    )?;
    let untargeted = compile(root.path());
    assert_eq!(
        untargeted.err(),
        Some(ToolchainError::Missing {
            tool: "the Rust target `wasm32-unknown-unknown`".to_owned(),
            install: "install it with `rustup target add wasm32-unknown-unknown`".to_owned()
        })
    );
    // Without a lock file, the build writes one, which later builds keep to.
    let unlocked = scratch()?;
    package(unlocked.path(), "[lib]\ncrate-type = [\"cdylib\"]\n", "")?;
    std::fs::remove_file(unlocked.path().join("Cargo.lock")).map_err(|error| error.to_string())?;
    let first = compile(unlocked.path());
    assert!(
        refused(&first, "not built with the WhisperCMS SDK"),
        "{:?}",
        first.err()
    );
    assert!(unlocked.path().join("Cargo.lock").is_file());
    write(root.path(), &[("Cargo.toml", "[package\n")])?;
    let unreadable = output(compile(root.path()));
    assert!(unreadable.contains("Cargo.toml"), "{unreadable}");
    Ok(())
}
