//! Contract tests for `source_rule_findings` and the `source-rules` guardrail (research R5): no
//! test modules in `src/`, no target-specific code in the core, no coverage exclusions.

use crate::temp;

use xtask::{
    ConfigFile, GuardrailName, Outcome, ProcessRunner, SourceFile, assemblyscript_findings, check,
    endpoint_findings, service_findings, setting_findings, source_rule_findings,
};

use temp::temp_workspace;

fn source_findings(path: &str, text: &str) -> Vec<(String, String)> {
    source_rule_findings(&[SourceFile::new(path, text)], &[])
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect()
}

fn finding(rule: &str, location: &str) -> (String, String) {
    (format!("source-rules: {rule}"), location.into())
}

#[test]
fn cfg_test_in_src_is_a_finding_in_every_form() {
    let cases = [
        "#[cfg(test)]\nmod tests {}\n",
        "#[cfg(any(unix, test))]\nmod tests {}\n",
        "#[cfg(all(feature = \"x\", not(test)))]\nfn f() {}\n",
        "#[cfg_attr(test, derive(Debug))]\nstruct S;\n",
        "fn f() -> bool {\n    cfg!(test)\n}\n",
    ];
    for (index, text) in cases.iter().enumerate() {
        let line = if index == 4 { 2 } else { 1 };
        assert_eq!(
            source_findings("crates/adapter-x/src/lib.rs", text),
            vec![finding(
                "test code in src/",
                &format!("crates/adapter-x/src/lib.rs:{line}")
            )],
            "{text}"
        );
    }
}

#[test]
fn cfg_test_outside_src_is_allowed() {
    let text = "#[cfg(test)]\nmod helpers {}\n";
    assert_eq!(
        source_findings("crates/adapter-x/tests/it.rs", text),
        Vec::new()
    );
    assert_eq!(
        source_findings("crates/adapter-x/build.rs", text),
        Vec::new()
    );
    assert_eq!(source_findings("build.rs", text), Vec::new());
}

#[test]
fn other_cfg_predicates_in_src_are_allowed() {
    let text = "#[cfg(feature = \"test\")]\nfn f() {}\n#[cfg_attr(docsrs, doc = \"test\")]\nfn g() {}\n#[derive(Debug)]\nstruct S;\nfn h() {\n    tracing::info!(\"test\");\n}\n";
    assert_eq!(
        source_findings("crates/adapter-x/src/lib.rs", text),
        Vec::new()
    );
}

#[test]
fn target_specific_cfg_in_the_core_is_a_finding() {
    let cases = [
        "#[cfg(target_os = \"linux\")]\nfn f() {}\n",
        "#[cfg(target_family = \"wasm\")]\nfn f() {}\n",
        "#[cfg(not(target_arch = \"x86_64\"))]\nfn f() {}\n",
        "#[cfg(unix)]\nfn f() {}\n",
        "#[cfg(windows)]\nfn f() {}\n",
        "#[cfg_attr(windows, path = \"win.rs\")]\nmod imp;\n",
        "fn f() -> bool {\n    cfg!(target_os = \"ios\")\n}\n",
    ];
    for crate_name in ["domain", "application"] {
        for (index, text) in cases.iter().enumerate() {
            let line = if index == 6 { 2 } else { 1 };
            let path = format!("crates/{crate_name}/src/lib.rs");
            assert_eq!(
                source_findings(&path, text),
                vec![finding(
                    "target-specific code in the core",
                    &format!("{path}:{line}")
                )],
                "{text}"
            );
        }
    }
}

#[test]
fn target_specific_cfg_in_core_tests_is_a_finding_too() {
    let text = "#[cfg(unix)]\n#[test]\nfn f() {}\n";
    assert_eq!(
        source_findings("crates/domain/tests/platform.rs", text),
        vec![finding(
            "target-specific code in the core",
            "crates/domain/tests/platform.rs:1"
        )]
    );
}

#[test]
fn target_specific_cfg_outside_the_core_is_allowed() {
    let text = "#[cfg(target_os = \"linux\")]\nfn f() {}\n#[cfg(windows)]\nfn g() {}\n";
    assert_eq!(
        source_findings("crates/adapter-fs/src/lib.rs", text),
        Vec::new()
    );
    assert_eq!(
        source_findings("crates/whisper/src/main.rs", text),
        Vec::new()
    );
}

#[test]
fn state_that_changes_behind_a_shared_reference_is_a_finding_in_the_core() {
    let cases = [
        "use std::sync::{Arc, Mutex};\n",
        "struct S(std::sync::RwLock<u8>);\n",
        "struct S(std::sync::ReentrantLock<u8>);\n",
        "use std::sync::Condvar as Bell;\n",
        "struct S(std::cell::RefCell<u8>);\n",
        "struct S(std::cell::Cell<u8>);\n",
        "struct S(core::cell::UnsafeCell<u8>);\n",
        "use std::sync::atomic::AtomicU64;\n",
        "use std::sync::atomic::AtomicBool;\n",
        "static mut COUNT: u8 = 0;\n",
        "thread_local! { static COUNT: u8 = 0; }\n",
    ];
    for name in ["domain", "application"] {
        for text in cases {
            let path = format!("crates/{name}/src/lib.rs");
            let expected = finding("shared state in the core", &format!("{path}:1"));
            assert_eq!(source_findings(&path, text), [expected], "{text}");
        }
    }
}

#[test]
fn shared_state_elsewhere_and_what_is_filled_once_is_allowed() {
    let state = "use std::sync::Mutex;\n";
    for path in [
        "crates/adapter-x/src/lib.rs",
        "crates/domain/tests/it/main.rs",
    ] {
        assert_eq!(source_findings(path, state), Vec::new(), "{path}");
    }
    let once = "use std::sync::{LazyLock, OnceLock};\nuse std::cell::OnceCell;\nstatic A: u8 = 1;\n\
                struct Atomicity;\n";
    let path = "crates/application/src/lib.rs";
    assert_eq!(source_findings(path, once), Vec::new());
}

#[test]
fn a_predicate_breaking_both_rules_gives_both_findings() {
    assert_eq!(
        source_findings(
            "crates/domain/src/lib.rs",
            "#[cfg(all(test, unix))]\nmod t {}\n"
        ),
        vec![
            finding("test code in src/", "crates/domain/src/lib.rs:1"),
            finding(
                "target-specific code in the core",
                "crates/domain/src/lib.rs:1"
            ),
        ]
    );
}

#[test]
fn coverage_attributes_anywhere_under_crates_are_findings() {
    let cases = [
        (
            "crates/adapter-x/src/lib.rs",
            "#[coverage(off)]\nfn f() {}\n",
        ),
        (
            "crates/adapter-x/src/lib.rs",
            "#![coverage(off)]\nfn f() {}\n",
        ),
        (
            "crates/adapter-x/tests/it.rs",
            "#[no_coverage]\nfn f() {}\n",
        ),
        (
            "crates/adapter-x/src/lib.rs",
            "#[cfg_attr(coverage_nightly, coverage(off))]\nfn f() {}\n",
        ),
    ];
    for (path, text) in cases {
        assert_eq!(
            source_findings(path, text),
            vec![finding("coverage exclusion", &format!("{path}:1"))],
            "{text}"
        );
    }
}

#[test]
fn coverage_text_inside_a_string_literal_is_not_a_finding() {
    let text = "const S: &str = \"#[coverage(off)] ignore-filename-regex\";\n";
    assert_eq!(
        source_findings("crates/adapter-x/src/lib.rs", text),
        Vec::new()
    );
}

#[test]
fn ignore_filename_regex_in_a_config_file_is_a_finding() {
    let configs = [
        ConfigFile::new("Cargo.toml", "[workspace]\n"),
        ConfigFile::new(
            ".cargo/config.toml",
            "[alias]\ncov = \"llvm-cov --ignore-filename-regex main\"\n",
        ),
        ConfigFile::new(
            "Makefile.toml",
            "[tasks.cov]\nargs = [\"--ignore-filename-regex\", \"x\"]\n",
        ),
        ConfigFile::new("crates/x/Cargo.toml", "[package]\nname = \"x\"\n"),
    ];
    let found: Vec<(String, String)> = source_rule_findings(&[], &configs)
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect();
    assert_eq!(
        found,
        vec![
            finding("coverage exclusion", ".cargo/config.toml:2"),
            finding("coverage exclusion", "Makefile.toml:2"),
        ]
    );
}

#[test]
fn an_unparsable_source_is_a_finding_not_a_panic() {
    assert_eq!(
        source_findings("crates/domain/src/lib.rs", "fn f( {\n"),
        vec![finding("unparsable file", "crates/domain/src/lib.rs:1")]
    );
}

fn guardrail(root: &std::path::Path) -> Outcome {
    check(root, &[GuardrailName::SourceRules], &ProcessRunner)
        .results()
        .first()
        .map_or(Outcome::Passed, |r| r.outcome.clone())
}

#[test]
fn the_guardrail_reads_sources_and_configuration_files() -> Result<(), String> {
    let clean = temp_workspace(
        "rules-clean",
        &[
            ("Cargo.toml", b"[workspace]\n"),
            ("crates/domain/src/lib.rs", b"pub fn f() {}\n"),
            (
                "crates/domain/tests/fixtures/w/src/lib.rs",
                b"#[cfg(test)]\nmod t {}\n",
            ),
        ],
    )?;
    assert_eq!(guardrail(&clean), Outcome::Passed);
    let failing = temp_workspace(
        "rules-config",
        &[
            ("Makefile.toml", b"args = [\"--ignore-filename-regex\"]\n"),
            ("crates/domain/src/lib.rs", b"pub fn f() {}\n"),
        ],
    )?;
    assert!(matches!(guardrail(&failing), Outcome::Failed(_)));
    Ok(())
}

#[test]
fn the_guardrail_fails_when_the_workspace_cannot_be_read() -> Result<(), String> {
    let no_crates = temp_workspace("rules-nocrates", &[("Cargo.toml", b"[workspace]\n")])?;
    let bad_source = temp_workspace("rules-utf8", &[("crates/domain/src/lib.rs", b"\xff")])?;
    for root in [no_crates, bad_source] {
        let outcome = guardrail(&root);
        let Outcome::Failed(findings) = &outcome else {
            panic!("expected a failure for {}, got {outcome:?}", root.display());
        };
        assert!(
            findings
                .iter()
                .all(|f| f.rule == "workspace: unreadable file"),
            "{findings:?}"
        );
    }
    Ok(())
}

const SHA: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";

fn workflow_findings(path: &str, text: &str) -> Vec<(String, String)> {
    source_rule_findings(&[], &[ConfigFile::new(path, text)])
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect()
}

#[test]
fn actions_pinned_to_a_commit_local_actions_and_docker_images_pass() {
    let text = format!(
        "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{SHA} # v7.0.1\n      \
         - name: x\n        uses: \"owner/repo/sub@{SHA}\"\n      - uses: ./.github/actions/local\n      \
         - uses: docker://alpine:3\n      - run: echo uses: nothing@v1\n"
    );
    assert_eq!(
        workflow_findings(".github/workflows/ci.yml", &text),
        Vec::new()
    );
}

#[test]
fn unpinned_actions_are_findings_with_file_and_line() {
    let short = &SHA[1..];
    let text = format!(
        "steps:\n  - uses: actions/checkout@v7\n  - uses: actions/cache@main\n  \
         - uses: actions/setup@{short}\n  - uses: owner/no-ref\n  - uses: 'a/b@{SHA}'\n"
    );
    assert_eq!(
        workflow_findings(".github/workflows/ci.yml", &text),
        vec![
            finding("pinned-action", ".github/workflows/ci.yml:2"),
            finding("pinned-action", ".github/workflows/ci.yml:3"),
            finding("pinned-action", ".github/workflows/ci.yml:4"),
            finding("pinned-action", ".github/workflows/ci.yml:5"),
        ]
    );
}

#[test]
fn only_workflows_and_actions_are_checked_for_pins() {
    let text = "steps:\n  - uses: actions/checkout@v7\n";
    for path in [
        ".github/workflows/ci.yaml",
        ".github/actions/setup/action.yml",
        ".github/actions/a/b/action.yaml",
    ] {
        assert_eq!(workflow_findings(path, text).len(), 1, "{path}");
    }
    for path in [
        ".github/dependabot.yml",
        ".github/workflows/nested/ci.yml",
        ".github/workflows/README.md",
        ".github/actions/setup/other.yml",
        ".github/actions/setup/action.txt",
        "Cargo.toml",
    ] {
        assert_eq!(workflow_findings(path, text), Vec::new(), "{path}");
    }
}

#[test]
fn the_guardrail_reads_workflows_and_actions() -> Result<(), String> {
    let root = temp_workspace(
        "source-rules-workflows",
        &[
            ("crates/x/src/lib.rs", b"//! x\n"),
            (".github/workflows/ci.yml", b"steps:\n  - uses: a/b@v1\n"),
            (
                ".github/actions/setup/action.yml",
                b"runs:\n  steps:\n    - uses: c/d@main\n",
            ),
            (".github/pull_request_template.md", b"uses: e/f@v1\n"),
        ],
    )?;
    let text = match guardrail(&root) {
        Outcome::Failed(findings) => findings
            .iter()
            .map(|f| f.location.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        other => format!("not a failure: {other:?}"),
    };
    assert!(text.contains(".github/workflows/ci.yml:2"), "{text}");
    assert!(
        text.contains(".github/actions/setup/action.yml:3"),
        "{text}"
    );
    assert!(!text.contains("pull_request_template"), "{text}");
    Ok(())
}

/// Library code, a binary, tests, and `xtask`: where the library-only rules do and don't apply.
const PLACES: [(&str, bool); 6] = [
    ("crates/application/src/lib.rs", true),
    ("crates/adapter-x/src/deep/module.rs", true),
    ("crates/whisper/src/main.rs", false),
    ("crates/whisper/src/bin/tool.rs", false),
    ("crates/application/tests/use_case.rs", false),
    ("crates/xtask/src/lib.rs", false),
];

#[test]
fn library_code_is_src_outside_binaries_and_xtask() {
    for (path, library) in PLACES {
        assert_eq!(
            SourceFile::new(path, "").is_library_code(),
            library,
            "{path}"
        );
    }
    assert!(!SourceFile::new("build.rs", "").is_library_code());
    assert!(!SourceFile::new("crates/domain/build.rs", "").is_library_code());
}

#[test]
fn untyped_errors_in_library_code_are_findings_with_their_line() {
    let forms = [
        "use anyhow::Result;",
        "pub fn f() -> anyhow::Result<()> { Ok(()) }",
        "pub fn f() -> Result<(), eyre::Report> { Ok(()) }",
        "pub fn f() -> color_eyre::Result<()> { Ok(()) }",
        "pub fn f() -> Result<(), Box<dyn std::error::Error>> { Ok(()) }",
        "pub fn f() -> Result<(), Box<dyn Error + Send + Sync>> { Ok(()) }",
    ];
    for form in forms {
        let text = format!("//! Docs.\n\n{form}\n");
        for (path, library) in PLACES {
            let expected = if library {
                vec![finding("untyped-error", &format!("{path}:3"))]
            } else {
                Vec::new()
            };
            assert_eq!(source_findings(path, &text), expected, "{form} in {path}");
        }
    }
}

#[test]
fn an_untyped_error_finding_points_to_the_conventions() {
    let found = source_rule_findings(
        &[SourceFile::new(
            "crates/domain/src/lib.rs",
            "use anyhow::Context;\n",
        )],
        &[],
    );
    let message = found.first().map_or("", |f| f.message.as_str());
    assert!(message.contains("anyhow"), "{message}");
    assert!(
        message.contains("docs/contributing/observability.md"),
        "{message}"
    );
}

#[test]
fn typed_errors_and_other_trait_objects_are_not_findings() {
    let text = "use serde;\n#[derive(Debug, thiserror::Error)]\n#[error(\"bad\")]\npub struct E;\n\
                pub fn f(g: Box<dyn Fn() -> u8>) -> Result<u8, E> { Ok(g()) }\n\
                pub fn h() -> Result<(), std::io::Error> { Ok(()) }\n";
    assert_eq!(
        source_findings("crates/domain/src/lib.rs", text),
        Vec::new()
    );
}

#[test]
fn direct_printing_in_library_code_is_a_finding_with_its_line() {
    for mac in [
        "println!(\"x\")",
        "eprintln!(\"x\")",
        "print!(\"x\")",
        "eprint!(\"x\")",
        "dbg!(1)",
    ] {
        let text = format!("//! Docs.\n\npub fn f() {{\n    {mac};\n}}\n");
        for (path, library) in PLACES {
            let expected = if library {
                vec![finding("direct-print", &format!("{path}:4"))]
            } else {
                Vec::new()
            };
            assert_eq!(source_findings(path, &text), expected, "{mac} in {path}");
        }
    }
}

#[test]
fn a_direct_print_finding_points_to_the_conventions() {
    let found = source_rule_findings(
        &[SourceFile::new(
            "crates/domain/src/lib.rs",
            "fn f() { std::println!(\"x\"); }\n",
        )],
        &[],
    );
    let message = found.first().map_or("", |f| f.message.as_str());
    assert!(message.contains("println!"), "{message}");
    assert!(
        message.contains("docs/contributing/observability.md"),
        "{message}"
    );
}

#[test]
fn writing_to_an_explicit_writer_is_not_a_finding() {
    let text = "use std::io::Write;\npub fn f(out: &mut impl Write) -> std::io::Result<()> {\n    \
                writeln!(out, \"x\")?;\n    write!(out, \"y\")\n}\n";
    assert_eq!(
        source_findings("crates/domain/src/lib.rs", text),
        Vec::new()
    );
}

/// The AssemblyScript SDK (specs/024-extension-sdk research R17): every export has a documentation
/// comment, and every name that plugins can use is named in a fixture plugin.
fn sdk_findings(sdk: &[(&str, &str)], fixtures: &[&str]) -> Vec<(String, String)> {
    let sdk: Vec<ConfigFile> = sdk
        .iter()
        .map(|(name, text)| ConfigFile::new(format!("sdk/assemblyscript/assembly/{name}"), *text))
        .collect();
    let fixtures: Vec<ConfigFile> = fixtures
        .iter()
        .map(|text| {
            ConfigFile::new(
                "crates/whisper/tests/fixtures/sdk/assemblyscript/a/assembly/index.ts",
                *text,
            )
        })
        .collect();
    assemblyscript_findings(&sdk, &fixtures)
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect()
}

const DOCUMENTED: &str = "\
/** A. */
export const A: i32 = 1;

/**
 * B,
 * over lines.
 */
// @ts-ignore: decorator
@inline
export function b(): void {}

/** The namespace. */
export namespace c {
  /** Its member. */
  export function d(): void {}
  /** Another. */
  export let e: string | null = null;
}

/** A declared function. */
// @ts-ignore: decorator
@external(\"m\", \"f\")
export declare function f(): i32;

/** A class. */
export class G {}

/** An enum. */
export enum H { I }
";

#[test]
fn every_documented_export_of_the_assemblyscript_sdk_passes() {
    let index = "/** The interface. */\nexport const VERSION: string = \"1\";\nexport { A, b } from \"./a\";\nexport {\n  c,\n  G as Gee,\n} from \"./a\";\n";
    let fixture = "import { A, b, c, Gee, VERSION } from \"@whispercms/sdk\";\nc.d(); c.e;\n";
    assert_eq!(
        sdk_findings(&[("a.ts", DOCUMENTED), ("index.ts", index)], &[fixture]),
        Vec::new()
    );
}

#[test]
fn an_export_without_a_documentation_comment_is_a_finding_with_its_line() {
    let cases = [
        ("export const A = 1;\n", 1),
        (
            "// A line comment is not documentation.\nexport function b(): void {}\n",
            2,
        ),
        ("/* Nor is a plain block. */\nexport class C {}\n", 2),
        ("/** Spaced. */\n\nexport enum D { E }\n", 3),
        (
            "/** N. */\nexport namespace n {\n  export function f(): void {}\n}\n",
            3,
        ),
        (
            "// @ts-ignore: decorator\n@external(\"m\", \"f\")\nexport declare function f(): i32;\n",
            3,
        ),
        ("x;\n */\nexport let g = 1;\n", 3),
        (
            "/** H. */\nexport enum H {\n  /** I. */\n  I = -1,\n  J,\n}\n",
            5,
        ),
    ];
    for (text, line) in cases {
        assert_eq!(
            // Only the namespace's member is one that plugins can use, and this names it.
            sdk_findings(&[("a.ts", text)], &["f"]),
            vec![finding(
                "undocumented AssemblyScript export",
                &format!("sdk/assemblyscript/assembly/a.ts:{line}")
            )],
            "{text}"
        );
    }
}

#[test]
fn a_name_that_plugins_can_use_and_no_fixture_names_is_a_finding() {
    let index = "/** V. */\nexport const VERSION: string = \"1\";\nexport { A, b } from \"./a\";\nexport {\n  c,\n  G as Gee,\n} from \"./a\";\n";
    // Part of a longer word is not the name; what only the SDK uses is not checked.
    let fixture = "import { VERSIONS, Gee } from \"@whispercms/sdk\";\nAb; bc; c.dd; e_;\n";
    let found = sdk_findings(&[("a.ts", DOCUMENTED), ("index.ts", index)], &[fixture]);
    let rule = "AssemblyScript export in no fixture";
    assert_eq!(
        found,
        vec![
            finding(rule, "sdk/assemblyscript/assembly/a.ts:15"),
            finding(rule, "sdk/assemblyscript/assembly/a.ts:17"),
            finding(rule, "sdk/assemblyscript/assembly/index.ts:2"),
            finding(rule, "sdk/assemblyscript/assembly/index.ts:3"),
            finding(rule, "sdk/assemblyscript/assembly/index.ts:3"),
        ]
    );
}

#[test]
fn a_method_that_only_the_generated_entry_calls_needs_no_fixture_but_a_comment() {
    let class =
        "/** A. */\nexport class A {\n  /** B. */\n  check(): void {}\n  bare(): void {}\n}\n";
    let undocumented = "undocumented AssemblyScript export";
    let unnamed = "AssemblyScript export in no fixture";
    let at = |file: &str, line: u32| format!("sdk/assemblyscript/assembly/{file}:{line}");
    assert_eq!(
        sdk_findings(&[("entry.ts", class)], &[]),
        vec![finding(undocumented, &at("entry.ts", 5))]
    );
    // That of a class of plugins is reached by the classes that the build writes into a fixture.
    let written = "// Written by the build.\nvalues.check(); values.bare();\n";
    assert_eq!(
        sdk_findings(&[("plugin-events.ts", class)], &[written]),
        vec![finding(undocumented, &at("plugin-events.ts", 5))]
    );
    assert_eq!(
        sdk_findings(&[("plugin-events.ts", class)], &[]),
        vec![
            finding(undocumented, &at("plugin-events.ts", 5)),
            finding(unnamed, &at("plugin-events.ts", 4)),
            finding(unnamed, &at("plugin-events.ts", 5)),
        ]
    );
}

#[test]
fn the_guardrail_reads_the_assemblyscript_sdk_and_its_fixtures() -> Result<(), String> {
    let fixtures = "crates/whisper/tests/fixtures/sdk/assemblyscript";
    let index: &[u8] = b"/** V. */\nexport const VERSION = 1;\n";
    let used = format!("{fixtures}/used/assembly/index.ts");
    let ignored = [
        (
            format!("{fixtures}/node_modules/assembly/index.ts"),
            b"VERSION" as &[u8],
        ),
        (format!("{fixtures}/package.json"), b"VERSION"),
        (format!("{fixtures}/other/assembly/notes.md"), b"VERSION"),
        (format!("{fixtures}/bare/package.json"), b"{}"),
        (
            "sdk/assemblyscript/assembly/README.md".to_owned(),
            b"export const X = 1;",
        ),
    ];
    let mut files: Vec<(&str, &[u8])> = vec![
        ("crates/x/src/lib.rs", b"//! x\n"),
        ("sdk/assemblyscript/assembly/index.ts", index),
    ];
    files.extend(ignored.iter().map(|(path, text)| (path.as_str(), *text)));
    let unused = temp_workspace("source-rules-as-unused", &files)?;
    let text = match guardrail(&unused) {
        Outcome::Failed(findings) => findings
            .iter()
            .map(|f| format!("{} {}", f.rule, f.location))
            .collect::<Vec<_>>()
            .join("\n"),
        other => format!("not a failure: {other:?}"),
    };
    assert_eq!(
        text,
        "source-rules: AssemblyScript export in no fixture sdk/assemblyscript/assembly/index.ts:2"
    );
    files.push((used.as_str(), b"VERSION;\n"));
    let passing = temp_workspace("source-rules-as-used", &files)?;
    assert_eq!(guardrail(&passing), Outcome::Passed);
    let without = temp_workspace(
        "source-rules-as-none",
        &[("crates/x/src/lib.rs", b"//! x\n")],
    )?;
    assert_eq!(guardrail(&without), Outcome::Passed);
    files.push(("sdk/assemblyscript/assembly/bad.ts", b"\xff"));
    let unreadable = temp_workspace("source-rules-as-unreadable", &files)?;
    let outcome = guardrail(&unreadable);
    let Outcome::Failed(findings) = &outcome else {
        panic!("expected a failure, got {outcome:?}");
    };
    assert_eq!(
        findings
            .iter()
            .map(|f| (f.rule.as_str(), f.location.as_str()))
            .collect::<Vec<_>>(),
        [(
            "workspace: unreadable file",
            "sdk/assemblyscript/assembly/bad.ts"
        )]
    );
    Ok(())
}

/// specs/025-theme-runtime T074: what themes use are mostly methods of classes.
#[test]
fn every_method_of_a_class_that_authors_use_is_documented_and_reached() {
    let sdk = "\
/** An answer. */
export class Answer {
  /** Its fields. */
  fields: string[] = [];

  constructor(public template: string) {}

  /** A page. */
  static page(template: string): Answer {
    if (template == \"\") return new Answer(\"\");
    return new Answer(template);
  }

  /** A value. */
  with<T>(name: string, value: T): Answer {
    return this.put(name);
  }

  private put(name: string): Answer {
    return this;
  }

  status(status: i32): Answer {
    return this;
  }

  /** What the host reads. */
  json(): string {
    return \"\";
  }
}

/** Not exported classes and functions have no methods for authors. */
class Hidden {
  shown(): void {}
}

/** What sends an answer. */
export function send(answer: Answer): void {
  answer.json();
}
";
    let status = finding(
        "undocumented AssemblyScript export",
        "sdk/assemblyscript/assembly/a.ts:23",
    );
    let page = "Answer.page(\"a\").with(\"b\", 1)";
    assert_eq!(
        sdk_findings(&[("a.ts", sdk)], &[&format!("{page}.status(200);")]),
        std::slice::from_ref(&status)
    );
    let unreached = |line| {
        finding(
            "AssemblyScript export in no fixture",
            &format!("sdk/assemblyscript/assembly/a.ts:{line}"),
        )
    };
    assert_eq!(
        sdk_findings(&[("a.ts", sdk)], &[page]),
        [status.clone(), unreached(23)]
    );
    assert_eq!(
        sdk_findings(&[("a.ts", sdk)], &["status page"]),
        [status, unreached(15)]
    );
}

#[test]
fn what_plugins_use_of_endpoints_needs_a_fixture_but_not_what_the_entry_calls() {
    let endpoint = "/** A. */\nexport function readIt(): void {}\n/** B. */\nexport class Used {}\n/** C. */\nexport class Lost {}\n";
    let entry = "import { readIt, Lost } from \"./endpoint\";\nconst request = readIt();\n";
    assert_eq!(
        sdk_findings(&[("endpoint.ts", endpoint), ("entry.ts", entry)], &["Used"]),
        [finding(
            "AssemblyScript export in no fixture",
            "sdk/assemblyscript/assembly/endpoint.ts:6"
        )]
    );
}

const HOST: &str = "\
pub const CONTENT: usize = 1 << 20;
const STATUSES: [u16; 2] = [200, 404];
const EMPTY: u16 = 204;
const REDIRECTS: [u16; 2] = [301, 303];
impl ContentType {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Text => \"text/plain\", Self::Png => \"image/png\" }
    }
}
impl EndpointHeader {
    pub const NAMES: [&'static str; 2] = [\"vary\", \"retry-after\"];
}
";
const RUST: &str = "\
const STATUSES: [u16; 3] = [200, 204, 404];
const REDIRECTS: [u16; 2] = [301, 303];
const CONTENT: usize = 1 << 20;
impl ContentType {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Text => \"text/plain\", Self::Png => \"image/png\" }
    }
}
impl EndpointHeader {
    pub const fn as_str(self) -> &'static str {
        match self { Self::RetryAfter => \"retry-after\", Self::Vary => \"vary\" }
    }
}
";
const ASSEMBLYSCRIPT: &str = "\
const TYPES: StaticArray<string> = [
  \"text/plain\",
  \"image/png\",
];
const HEADERS: StaticArray<string> = [\"vary\", \"retry-after\"];
";

#[test]
fn sdks_that_differ_from_the_host_in_what_endpoints_answer_are_findings() {
    let found = |rust: &str, assemblyscript: &str| -> Vec<(String, String)> {
        endpoint_findings([HOST, rust, assemblyscript])
            .into_iter()
            .map(|f| (f.location, f.message))
            .collect()
    };
    assert_eq!(found(RUST, ASSEMBLYSCRIPT), []);
    let (rust, other) = (
        "crates/sdk/src/answer.rs",
        "sdk/assemblyscript/assembly/endpoint.ts",
    );
    for (from, to, what) in [
        ("200, 204", "200", "the statuses of endpoints"),
        ("[301, 303]", "[301]", "the statuses of redirects of"),
        ("1 << 20", "1 << 10", "the largest content of"),
        ("image/png", "image/gif", "the types of"),
        ("\"vary\"", "\"varied\"", "the headers of"),
        // What is no longer written as this looks for it is not taken for right.
        ("const STATUSES", "const CODES", "the statuses of endpoints"),
    ] {
        let found = found(&RUST.replace(from, to), ASSEMBLYSCRIPT);
        let [(path, message)] = &*found else {
            panic!("{from}: {found:?}");
        };
        assert_eq!(path, rust);
        assert!(message.starts_with(what), "{message}");
    }
    let places: Vec<_> = found(RUST, "").into_iter().map(|(path, _)| path).collect();
    assert_eq!(places, [other, other]);
}

#[test]
fn the_guardrail_compares_both_sdks_with_the_host() -> Result<(), String> {
    let mut files: Vec<(&str, &[u8])> = vec![
        ("crates/domain/src/endpoint/answer.rs", HOST.as_bytes()),
        ("crates/sdk/src/answer.rs", RUST.as_bytes()),
    ];
    let without = temp_workspace("source-rules-endpoints-none", &files)?;
    let Outcome::Failed(findings) = guardrail(&without) else {
        panic!("an SDK without the lists passes");
    };
    let differ = "source-rules: an SDK that differs from the host";
    let count = findings.iter().filter(|f| f.rule == differ).count();
    assert_eq!(count, 2, "{findings:?}");
    files.push((
        "sdk/assemblyscript/assembly/endpoint.ts",
        ASSEMBLYSCRIPT.as_bytes(),
    ));
    let same = temp_workspace("source-rules-endpoints-same", &files)?;
    assert_eq!(guardrail(&same), Outcome::Passed);
    Ok(())
}

const SERVICE_HOST: &str = "\
impl ServiceMethod {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Get => \"GET\", Self::Post => \"POST\" }
    }
}
impl CallRefusal {
    pub const fn code(self) -> i32 {
        match self { Self::Phase => -1, Self::Room => -5, }
    }
    pub const fn as_str(self) -> &'static str {
        match self { Self::Phase => \"phase\", Self::Room => \"room\" }
    }
}
";
const SERVICE_FAILED: &str = "\
impl CallFailure {
    pub const fn as_str(self) -> &'static str {
        match self { Self::NoKey => \"no-key\", Self::Paused => \"paused\" }
    }
}
";
const SERVICE_RUST: &str = "\
impl ServiceRequest {
    const METHODS: [&'static str; 2] = [\"GET\", \"POST\"];
}
impl CallRefusal {
    pub const fn number(self) -> i32 {
        match self { Self::Phase => -1, Self::Room => -5, Self::Other(number) => number }
    }
    pub const fn name(self) -> &'static str {
        match self { Self::Phase => \"phase\", Self::Room => \"room\", _ => \"other\" }
    }
}
impl CallFailure {
    pub const fn name(self) -> &'static str {
        match self { Self::NoKey => \"no-key\", Self::Paused => \"paused\", _ => \"other\" }
    }
}
";
const SERVICE_ASSEMBLYSCRIPT: &str = "\
/** A. */
export enum CallRefusal {
  /** B. */
  None = 0,
  /** C. */
  Phase = -1,
  /** D. */
  Room = -5,
}
const REFUSALS: StaticArray<string> = [\"none\", \"phase\", \"room\"];
const FAILURES: StaticArray<string> = [\"none\", \"no-key\", \"paused\", \"other\"];
/** E. */
export class ServiceRequest {
  /** F. */
  static get(path: string): ServiceRequest {
    return new ServiceRequest(\"GET\", path);
  }
  /** G. */
  static post(path: string): ServiceRequest {
    return new ServiceRequest(\"POST\", path);
  }
  /** H. */
  header(name: string): ServiceRequest {
    return this;
  }
}
";
const SERVICE_FIXTURE: &str = "CallRefusal.None; CallRefusal.Phase; CallRefusal.Room;
ServiceRequest.get(\"/\").header(\"a\"); ServiceRequest.post(\"/\");";

#[test]
fn sdks_that_differ_from_the_host_in_calls_to_services_are_findings() {
    let host = format!("{SERVICE_HOST}{SERVICE_FAILED}");
    let found = |rust: &str, assemblyscript: &str| -> Vec<(String, String)> {
        service_findings([&host, rust, assemblyscript])
            .into_iter()
            .map(|f| (f.location, f.message))
            .collect()
    };
    assert_eq!(found(SERVICE_RUST, SERVICE_ASSEMBLYSCRIPT), []);
    for (from, to, what) in [
        ("\"POST\"", "\"PUT\"", "the methods of calls"),
        ("\"room\"", "\"full\"", "the refusals of calls"),
        ("-5", "-6", "the numbers of refusals of calls"),
        ("\"no-key\"", "\"keyless\"", "the failures of calls"),
    ] {
        let rust = found(&SERVICE_RUST.replace(from, to), SERVICE_ASSEMBLYSCRIPT);
        let other = found(SERVICE_RUST, &SERVICE_ASSEMBLYSCRIPT.replace(from, to));
        for (found, path) in [
            (rust, "crates/sdk/src/service.rs"),
            (other, "sdk/assemblyscript/assembly/service.ts"),
        ] {
            let [(location, message)] = &*found else {
                panic!("{from}: {found:?}");
            };
            assert_eq!(location, path);
            assert!(message.starts_with(what), "{message}");
        }
    }
    assert_eq!(found(SERVICE_RUST, "").len(), 4);
}

#[test]
fn the_guardrail_compares_the_services_of_both_sdks_with_the_host() -> Result<(), String> {
    let mut files: Vec<(&str, &[u8])> = vec![
        ("crates/domain/src/service/call.rs", SERVICE_HOST.as_bytes()),
        (
            "crates/domain/src/service/outcome.rs",
            SERVICE_FAILED.as_bytes(),
        ),
        ("crates/sdk/src/service.rs", SERVICE_RUST.as_bytes()),
        (
            "crates/whisper/tests/fixtures/sdk/assemblyscript/a/assembly/index.ts",
            SERVICE_FIXTURE.as_bytes(),
        ),
    ];
    let without = temp_workspace("source-rules-services-none", &files)?;
    let Outcome::Failed(findings) = guardrail(&without) else {
        panic!("an SDK without the lists passes");
    };
    let differ = "source-rules: an SDK that differs from the host";
    let count = findings.iter().filter(|f| f.rule == differ).count();
    assert_eq!(count, 4, "{findings:?}");
    files.push((
        "sdk/assemblyscript/assembly/service.ts",
        SERVICE_ASSEMBLYSCRIPT.as_bytes(),
    ));
    let same = temp_workspace("source-rules-services-same", &files)?;
    assert_eq!(guardrail(&same), Outcome::Passed);
    Ok(())
}

const FIELD_TYPES: &str = "\
impl FieldName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl FieldType {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Text => \"text\", Self::LongText => \"long_text\", Self::Reference => \"reference\" }
    }
}
";
const SETTING_KINDS: &str = "\
impl SettingType {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Color => \"color\", other => other.field_type().as_str() }
    }
}
";
const SETTING_RUST: &str = "\
pub mod types {
    pub type text = String;
    pub type long_text = String;
    pub type color = String;
}
const DENIED: i32 = -2;
const NONE: i32 = -3;
";
const SETTING_HOST: [&str; 2] = [
    "const NOT_GRANTED: i32 = -2;\n",
    "const NO_VALUE: i32 = -3;\n",
];
const SETTING_ASSEMBLYSCRIPT: &str = "const DENIED: i32 = -2;\nconst NONE: i32 = -3;\n";

#[test]
fn sdks_that_differ_from_the_host_in_settings_are_findings() {
    let host = SETTING_HOST.concat();
    let found = |rust: &str, assemblyscript: &str| -> Vec<String> {
        setting_findings(
            [FIELD_TYPES, SETTING_KINDS, rust],
            [&host, rust, assemblyscript],
        )
        .into_iter()
        .map(|f| format!("{}: {}", f.location, f.message))
        .collect()
    };
    assert_eq!(found(SETTING_RUST, SETTING_ASSEMBLYSCRIPT), [""; 0]);
    let types = "crates/sdk/src/setting.rs: the types of settings are not";
    let results = "crates/sdk/src/setting.rs: the results of reading settings are not";
    for (from, to, says) in [
        ("long_text", "prose", types),
        ("pub type color = String;", "", types),
        ("-2", "-1", results),
        ("NONE", "NOTHING", results),
    ] {
        let found = found(&SETTING_RUST.replace(from, to), SETTING_ASSEMBLYSCRIPT);
        assert_eq!(found.len(), 1, "{from}: {found:?}");
        assert!(found[0].starts_with(says), "{found:?}");
    }
    let other = found(SETTING_RUST, "");
    let says = "sdk/assemblyscript/assembly/setting.ts: the results of reading settings are not";
    assert!(other.len() == 1 && other[0].starts_with(says), "{other:?}");
}

#[test]
fn the_guardrail_compares_the_settings_of_both_sdks_with_the_host() -> Result<(), String> {
    let mut files: Vec<(&str, &[u8])> = vec![
        ("crates/domain/src/content/field.rs", FIELD_TYPES.as_bytes()),
        (
            "crates/domain/src/setting/kind.rs",
            SETTING_KINDS.as_bytes(),
        ),
        (
            "crates/adapter-sandbox/src/host.rs",
            SETTING_HOST[0].as_bytes(),
        ),
        (
            "crates/adapter-sandbox/src/settings.rs",
            SETTING_HOST[1].as_bytes(),
        ),
        ("crates/sdk/src/setting.rs", SETTING_RUST.as_bytes()),
    ];
    let without = temp_workspace("source-rules-settings-none", &files)?;
    let Outcome::Failed(findings) = guardrail(&without) else {
        panic!("an SDK without the results passes");
    };
    assert_eq!(findings.iter().count(), 1, "{findings:?}");
    files.push((
        "sdk/assemblyscript/assembly/setting.ts",
        SETTING_ASSEMBLYSCRIPT.as_bytes(),
    ));
    let same = temp_workspace("source-rules-settings-same", &files)?;
    assert_eq!(guardrail(&same), Outcome::Passed);
    Ok(())
}
