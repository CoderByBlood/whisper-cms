//! Contract tests for `source_rule_findings` and the `source-rules` guardrail (research R5): no
//! test modules in `src/`, no target-specific code in the core, no coverage exclusions.

#[path = "support/temp.rs"]
mod temp;

use xtask::{
    ConfigFile, GuardrailName, Outcome, ProcessRunner, SourceFile, check, source_rule_findings,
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
    assert!(message.contains("docs/observability.md"), "{message}");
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
    assert!(message.contains("docs/observability.md"), "{message}");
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
