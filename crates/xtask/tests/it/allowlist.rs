//! Contract tests for `parse_allowlist`, `allowlist_findings`, and the `allowlist` guardrail
//! (contracts/allowlist-format.md; data-model.md `Allowlist.[[dyn]]` fields `path`,
//! `trait_object`, `reason`, `plan`, and `Allowlist.[[unsafe]]` fields `crate`, `module`, `reason`,
//! `plan`).

use crate::temp;

use std::path::PathBuf;

use xtask::{
    Allowlist, DynEntry, GuardrailName, Outcome, ProcessRunner, SourceFile, UnsafeEntry,
    allowlist_findings, check, parse_allowlist,
};

use temp::temp_workspace;

/// A root containing the plan files that entries cite.
fn root(name: &str) -> Result<PathBuf, String> {
    temp_workspace(name, &[("specs/001/plan.md", b"# plan\n")])
}

fn dyn_entry(path: &str, trait_object: &str) -> DynEntry {
    DynEntry {
        path: path.into(),
        trait_object: trait_object.into(),
        reason: "reviewed".into(),
        plan: "specs/001/plan.md".into(),
    }
}

fn unsafe_entry(crate_name: &str, module: &str) -> UnsafeEntry {
    UnsafeEntry {
        crate_name: crate_name.into(),
        module: module.into(),
        reason: "reviewed".into(),
        plan: "specs/001/plan.md".into(),
        no_miri: None,
    }
}

fn locations(allowlist: &Allowlist, sources: &[SourceFile]) -> Vec<(String, String)> {
    allowlist_findings(sources, allowlist)
        .into_iter()
        .map(|f| (f.rule, f.location))
        .collect()
}

fn finding(rule: &str, location: &str) -> (String, String) {
    (format!("allowlist: {rule}"), location.into())
}

const ROUTER: &str = "crates/adapter-http/src/router.rs";
const DYN_SOURCE: &str = "pub struct Router {\n    handlers: Vec<Box<dyn   Handler +Send>>,\n    fallback: Box<dyn Handler + Send>,\n}\n";

#[test]
fn an_empty_allowlist_with_clean_sources_has_no_findings() -> Result<(), String> {
    let allowlist =
        parse_allowlist("# no entries\n", &root("empty")?).map_err(|f| format!("{f:?}"))?;
    assert_eq!(allowlist, Allowlist::default());
    let sources = [SourceFile::new(
        "crates/domain/src/lib.rs",
        "pub fn f() -> u8 { 1 }\n",
    )];
    assert_eq!(locations(&allowlist, &sources), Vec::new());
    Ok(())
}

#[test]
fn entries_parse_with_every_field() -> Result<(), String> {
    let text = format!(
        "[[dyn]]\npath = \"{ROUTER}\"\ntrait_object = \"dyn Handler + Send\"\nreason = \"reviewed\"\nplan = \"specs/001/plan.md\"\n\n\
         [[unsafe]]\ncrate = \"adapter-ffi\"\nmodule = \"ffi::sys\"\nreason = \"reviewed\"\nplan = \"specs/001/plan.md\"\n"
    );
    let allowlist = parse_allowlist(&text, &root("parse")?).map_err(|f| format!("{f:?}"))?;
    assert_eq!(
        allowlist.dyn_entries,
        vec![dyn_entry(ROUTER, "dyn Handler + Send")]
    );
    assert_eq!(
        allowlist.unsafe_entries,
        vec![unsafe_entry("adapter-ffi", "ffi::sys")]
    );
    Ok(())
}

#[test]
fn an_unlisted_dyn_is_reported_at_its_line() {
    let sources = [SourceFile::new(ROUTER, DYN_SOURCE)];
    assert_eq!(
        locations(&Allowlist::default(), &sources),
        vec![
            finding("unlisted dyn", "crates/adapter-http/src/router.rs:2"),
            finding("unlisted dyn", "crates/adapter-http/src/router.rs:3"),
        ]
    );
}

#[test]
fn one_dyn_entry_covers_every_identical_use_in_its_file_ignoring_whitespace() {
    let allowlist = Allowlist {
        dyn_entries: vec![dyn_entry(ROUTER, "dyn Handler+Send")],
        unsafe_entries: Vec::new(),
    };
    let sources = [SourceFile::new(ROUTER, DYN_SOURCE)];
    assert_eq!(locations(&allowlist, &sources), Vec::new());
}

#[test]
fn a_dyn_entry_covers_only_its_own_file_and_type() {
    let allowlist = Allowlist {
        dyn_entries: vec![dyn_entry(ROUTER, "dyn Handler + Send")],
        unsafe_entries: Vec::new(),
    };
    let sources = [
        SourceFile::new(ROUTER, DYN_SOURCE),
        SourceFile::new(
            "crates/adapter-http/src/other.rs",
            "type H = Box<dyn Handler + Send>;\n",
        ),
        SourceFile::new(
            ROUTER.replace("router", "sync"),
            "type H = Box<dyn Handler>;\n",
        ),
    ];
    assert_eq!(
        locations(&allowlist, &sources),
        vec![
            finding("unlisted dyn", "crates/adapter-http/src/other.rs:1"),
            finding("unlisted dyn", "crates/adapter-http/src/sync.rs:1"),
        ]
    );
}

#[test]
fn a_dyn_entry_that_matches_nothing_is_stale() {
    let allowlist = Allowlist {
        dyn_entries: vec![dyn_entry(ROUTER, "dyn Handler")],
        unsafe_entries: Vec::new(),
    };
    let sources = [SourceFile::new(ROUTER, "pub struct Router;\n")];
    assert_eq!(
        locations(&allowlist, &sources),
        vec![finding(
            "stale entry",
            "allowlist.toml [[dyn]] path = \"crates/adapter-http/src/router.rs\", trait_object = \"dyn Handler\""
        )]
    );
}

const UNSAFE_SOURCE: &str = "\
pub fn read(p: *const u8) -> u8 {
    unsafe { *p }
}
pub unsafe fn raw() {}
pub struct S;
unsafe impl Send for S {}
pub unsafe trait T {}
unsafe extern \"C\" {
    fn abs(x: i32) -> i32;
}
pub trait U {
    unsafe fn m(&self);
}
impl S {}
";

#[test]
fn every_unlisted_unsafe_construct_is_reported_at_its_line() {
    let sources = [SourceFile::new(
        "crates/adapter-ffi/src/lib.rs",
        UNSAFE_SOURCE,
    )];
    let lines: Vec<String> = locations(&Allowlist::default(), &sources)
        .into_iter()
        .map(|(rule, location)| format!("{rule} {location}"))
        .collect();
    let expected: Vec<String> = [2, 4, 6, 7, 8, 12]
        .iter()
        .map(|line| format!("allowlist: unlisted unsafe crates/adapter-ffi/src/lib.rs:{line}"))
        .collect();
    let mut sorted = lines.clone();
    sorted.sort();
    let mut expected_sorted = expected;
    expected_sorted.sort();
    assert_eq!(sorted, expected_sorted, "{lines:?}");
}

#[test]
fn an_unsafe_entry_covers_its_module_file_or_directory() {
    let allowlist = Allowlist {
        dyn_entries: Vec::new(),
        unsafe_entries: vec![
            unsafe_entry("adapter-ffi", "ffi"),
            unsafe_entry("adapter-sys", "os::raw"),
        ],
    };
    let sources = [
        SourceFile::new("crates/adapter-ffi/src/ffi.rs", UNSAFE_SOURCE),
        SourceFile::new("crates/adapter-sys/src/os/raw/mod.rs", UNSAFE_SOURCE),
        SourceFile::new("crates/adapter-sys/src/os/raw/inner.rs", UNSAFE_SOURCE),
    ];
    assert_eq!(locations(&allowlist, &sources), Vec::new());
}

#[test]
fn an_unsafe_entry_does_not_cover_other_modules_or_crates() {
    let allowlist = Allowlist {
        dyn_entries: Vec::new(),
        unsafe_entries: vec![unsafe_entry("adapter-ffi", "ffi")],
    };
    let unsafe_block = "fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n";
    let sources = [
        SourceFile::new("crates/adapter-ffi/src/ffi.rs", unsafe_block),
        SourceFile::new("crates/adapter-ffi/src/ffi_extra.rs", unsafe_block),
        SourceFile::new("crates/adapter-other/src/ffi.rs", unsafe_block),
        SourceFile::new("build.rs", unsafe_block),
    ];
    assert_eq!(
        locations(&allowlist, &sources),
        vec![
            finding("unlisted unsafe", "crates/adapter-ffi/src/ffi_extra.rs:2"),
            finding("unlisted unsafe", "crates/adapter-other/src/ffi.rs:2"),
            finding("unlisted unsafe", "build.rs:2"),
        ]
    );
}

#[test]
fn an_unsafe_entry_that_matches_nothing_is_stale() {
    let allowlist = Allowlist {
        dyn_entries: Vec::new(),
        unsafe_entries: vec![unsafe_entry("adapter-ffi", "ffi")],
    };
    let sources = [SourceFile::new(
        "crates/adapter-ffi/src/ffi.rs",
        "pub fn safe() {}\n",
    )];
    assert_eq!(
        locations(&allowlist, &sources),
        vec![finding(
            "stale entry",
            "allowlist.toml [[unsafe]] crate = \"adapter-ffi\", module = \"ffi\""
        )]
    );
}

#[test]
fn an_unparsable_source_is_a_finding_not_a_panic() {
    let sources = [SourceFile::new(
        "crates/domain/src/lib.rs",
        "pub fn broken( {\n",
    )];
    assert_eq!(
        locations(&Allowlist::default(), &sources),
        vec![finding("unparsable file", "crates/domain/src/lib.rs:1")]
    );
}

fn parse_errors(text: &str, root: &std::path::Path) -> Vec<String> {
    parse_allowlist(text, root)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|f| format!("{} | {}", f.location, f.message))
        .collect()
}

#[test]
fn missing_or_empty_fields_are_findings_naming_the_entry() -> Result<(), String> {
    let root = root("fields")?;
    let errors = parse_errors(
        "[[dyn]]\npath = \"a.rs\"\ntrait_object = \"\"\n\n[[unsafe]]\ncrate = \"c\"\nreason = \"r\"\nplan = \"specs/001/plan.md\"\n",
        &root,
    );
    assert_eq!(
        errors,
        vec![
            "allowlist.toml [[dyn]] entry 1 | `trait_object` is missing or empty",
            "allowlist.toml [[dyn]] entry 1 | `reason` is missing or empty",
            "allowlist.toml [[dyn]] entry 1 | `plan` is missing or empty",
            "allowlist.toml [[unsafe]] entry 1 | `module` is missing or empty",
        ]
    );
    Ok(())
}

/// contracts/allowlist-format.md, `no_miri`: a reason, for `unsafe` only.
#[test]
fn why_miri_cannot_check_a_module_is_a_reason_of_its_own() -> Result<(), String> {
    let root = root("no-miri")?;
    let with = |line: &str| {
        format!(
            "[[unsafe]]\ncrate = \"c\"\nmodule = \"m\"\nreason = \"reviewed\"\nplan = \"specs/001/plan.md\"\n{line}"
        )
    };
    let given = parse_allowlist(&with("no_miri = \"it calls C\"\n"), &root);
    let expected = UnsafeEntry {
        no_miri: Some("it calls C".into()),
        ..unsafe_entry("c", "m")
    };
    assert_eq!(given.map(|list| list.unsafe_entries), Ok(vec![expected]));
    assert_eq!(
        parse_errors(&with("no_miri = \" \"\n"), &root),
        ["allowlist.toml [[unsafe]] entry 1 | `no_miri` is missing or empty"]
    );
    let text = "[[dyn]]\npath = \"a.rs\"\ntrait_object = \"dyn A\"\nreason = \"r\"\nplan = \"specs/001/plan.md\"\nno_miri = \"r\"\n";
    assert_eq!(
        parse_errors(text, &root),
        ["allowlist.toml [[dyn]] entry 1 | `no_miri` does not belong in this kind of entry"]
    );
    Ok(())
}

#[test]
fn a_plan_that_does_not_exist_is_a_finding() -> Result<(), String> {
    let errors = parse_errors(
        "[[unsafe]]\ncrate = \"c\"\nmodule = \"m\"\nreason = \"r\"\nplan = \"specs/999/plan.md\"\n",
        &root("plan")?,
    );
    assert_eq!(
        errors,
        vec![
            "allowlist.toml [[unsafe]] entry 1 | `plan` names `specs/999/plan.md`, which does not exist"
        ]
    );
    Ok(())
}

#[test]
fn fields_of_the_other_entry_kind_and_non_relative_paths_are_findings() -> Result<(), String> {
    let root = root("misplaced")?;
    let errors = parse_errors(
        "[[dyn]]\npath = \"C:\\\\src\\\\a.rs\"\ntrait_object = \"dyn A\"\nreason = \"r\"\nplan = \"specs/001/plan.md\"\ncrate = \"c\"\nmodule = \"m\"\n\n\
         [[unsafe]]\ncrate = \"c\"\nmodule = \"m\"\nreason = \"r\"\nplan = \"specs/001/plan.md\"\npath = \"/abs.rs\"\ntrait_object = \"dyn A\"\n",
        &root,
    );
    assert_eq!(errors.len(), 5, "{errors:?}");
    assert!(
        errors[0].ends_with("`crate` does not belong in this kind of entry"),
        "{errors:?}"
    );
    assert!(
        errors[2].contains("use a path relative to the repository root"),
        "{errors:?}"
    );
    Ok(())
}

#[test]
fn invalid_toml_and_unknown_fields_are_findings() -> Result<(), String> {
    let root = root("invalid")?;
    for text in ["[[dyn]\n", "[[dyn]]\nowner = \"me\"\n", "[[other]]\n"] {
        let errors = parse_errors(text, &root);
        assert_eq!(errors.len(), 1, "{text}: {errors:?}");
        assert!(errors[0].starts_with("allowlist.toml | "), "{errors:?}");
    }
    Ok(())
}

fn guardrail(root: &std::path::Path) -> Outcome {
    check(root, &[GuardrailName::Allowlist], &ProcessRunner)
        .results()
        .first()
        .map_or(Outcome::Passed, |r| r.outcome.clone())
}

#[test]
fn the_guardrail_reads_the_allowlist_and_every_source_under_crates() -> Result<(), String> {
    let clean = temp_workspace(
        "guardrail-clean",
        &[
            ("allowlist.toml", b"# none\n"),
            ("crates/domain/src/lib.rs", b"pub fn f() {}\n"),
            (
                "crates/domain/Cargo.toml",
                b"[package]\nname = \"domain\"\n",
            ),
            ("crates/domain/README.md", b"# domain\n"),
            (
                "crates/domain/tests/fixtures/x/src/lib.rs",
                b"type B = Box<dyn Fn()>;\n",
            ),
            (
                "crates/domain/target/debug/x.rs",
                b"type B = Box<dyn Fn()>;\n",
            ),
            // The templates of `whisper extension new`: text that becomes another project.
            (
                "crates/whisper/starters/rust/src/lib.rs",
                b"type B = Box<dyn Fn()>;\n",
            ),
        ],
    )?;
    assert_eq!(guardrail(&clean), Outcome::Passed);
    let failing = temp_workspace(
        "guardrail-dyn",
        &[
            ("allowlist.toml", b"# none\n"),
            ("crates/domain/src/lib.rs", b"pub type B = Box<dyn Fn()>;\n"),
        ],
    )?;
    assert!(matches!(guardrail(&failing), Outcome::Failed(_)));
    Ok(())
}

#[test]
fn the_guardrail_fails_without_a_readable_allowlist_or_workspace() -> Result<(), String> {
    let no_allowlist = temp_workspace("guardrail-none", &[("crates/domain/src/lib.rs", b"")])?;
    let no_crates = temp_workspace("guardrail-nocrates", &[("allowlist.toml", b"")])?;
    let bad_source = temp_workspace(
        "guardrail-utf8",
        &[
            ("allowlist.toml", b""),
            ("crates/domain/src/lib.rs", b"\xff\xfe"),
        ],
    )?;
    let invalid = temp_workspace("guardrail-invalid", &[("allowlist.toml", b"[[dyn]\n")])?;
    for root in [no_allowlist, no_crates, bad_source, invalid] {
        assert!(
            matches!(guardrail(&root), Outcome::Failed(_)),
            "{}",
            root.display()
        );
    }
    Ok(())
}
