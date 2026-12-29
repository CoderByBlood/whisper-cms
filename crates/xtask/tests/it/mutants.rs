//! Contract tests for mutation testing (contracts/xtask-lib.md "Mutation testing").

use crate::fake;
use crate::temp;

use std::collections::BTreeSet;
use std::path::Path;

use xtask::{
    Finding, Part, Quarter, ToolError, ToolOutput, mutant_findings, mutants_command, mutated_files,
};

use fake::{Fake, out};
use temp::temp_workspace;

const QUARTERS: [&str; 4] = ["1", "2", "3", "4"];

/// Source files enough that each quarter has some, with files that no quarter has.
const SOURCES: [(&str, &[u8]); 14] = [
    ("crates/a/src/lib.rs", b""),
    ("crates/a/src/one.rs", b""),
    ("crates/a/src/two.rs", b""),
    ("crates/a/src/three.rs", b""),
    ("crates/b/src/lib.rs", b""),
    ("crates/b/src/one.rs", b""),
    ("crates/b/src/two.rs", b""),
    ("crates/b/src/three/four.rs", b""),
    ("crates/sdk/src/lib.rs", b""),
    ("crates/sdk/src/wasm.rs", b""),
    ("crates/testkit/src/lib.rs", b""),
    ("crates/whisper/src/main.rs", b""),
    ("crates/a/tests/it/main.rs", b""),
    ("crates/a/Cargo.toml", b""),
];

fn repository() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn mutant_lines_become_findings_with_their_location() {
    let findings = mutant_findings(
        "crates/x/src/lib.rs:3:5: replace f -> bool with true\n\n",
        "crates/x/src/lib.rs:9:1: replace g with ()\nodd line\n",
    );
    assert_eq!(
        findings,
        vec![
            Finding::new(
                "mutants: missed",
                "crates/x/src/lib.rs:3:5",
                "replace f -> bool with true"
            ),
            Finding::new(
                "mutants: timeout",
                "crates/x/src/lib.rs:9:1",
                "replace g with ()"
            ),
            Finding::new("mutants: timeout", "odd line", ""),
        ]
    );
}

#[test]
fn a_quarter_is_a_number_from_one_to_four() {
    for text in QUARTERS {
        assert_eq!(
            text.parse::<Quarter>().map(|quarter| quarter.to_string()),
            Ok(text.to_owned())
        );
    }
    for text in ["0", "5", "", "one", "-1", "1/4"] {
        let error = text.parse::<Quarter>().err().unwrap_or_default();
        assert!(error.contains("from 1 to 4"), "{text}: {error}");
    }
}

#[test]
fn the_quarter_of_a_file_never_changes() {
    // Worked out with another implementation of FNV-1a.
    for (path, quarter) in [
        ("crates/domain/src/lib.rs", "1"),
        ("crates/application/src/index/codec.rs", "1"),
        ("crates/adapter-http/src/respond.rs", "1"),
        ("crates/adapter-templates/src/parse.rs", "4"),
    ] {
        assert_eq!(Quarter::of(path).to_string(), quarter, "{path}");
    }
}

#[test]
fn every_file_is_in_one_quarter_but_those_left_out() -> Result<(), String> {
    let root = temp_workspace("mutants-quarters", &SOURCES)?;
    let mut all = Vec::new();
    for quarter in QUARTERS {
        let files = mutated_files(&root, quarter.parse()?)?;
        assert!(files.is_sorted(), "{files:?}");
        all.extend(files);
    }
    all.sort();
    let expected: BTreeSet<String> = SOURCES[..9]
        .iter()
        .map(|(path, _)| (*path).to_owned())
        .collect();
    assert_eq!(all, expected.into_iter().collect::<Vec<_>>());
    Ok(())
}

#[test]
fn the_quarters_of_this_repository_are_about_as_large_as_each_other() -> Result<(), String> {
    let counts = QUARTERS
        .iter()
        .map(|quarter| Ok(mutated_files(repository(), quarter.parse()?)?.len()))
        .collect::<Result<Vec<usize>, String>>()?;
    let all: usize = counts.iter().sum();
    assert!(
        counts
            .iter()
            .all(|count| (all / 5..all / 3).contains(count)),
        "{counts:?}"
    );
    Ok(())
}

#[test]
fn one_part_of_a_quarter_is_tested_and_leaves_its_results() -> Result<(), String> {
    let root = temp_workspace("mutants-part", &SOURCES)?;
    let quarter: Quarter = "2".parse()?;
    let part: Part = "3/5".parse()?;
    for status in [
        (|_: &str, _: &[&str]| out(0, "tested")) as fake::Answer,
        |_, args| out(if args[0] == "build" { 0 } else { 2 }, "tested"),
        |_, args| out(if args[0] == "build" { 0 } else { 3 }, "tested"),
    ] {
        let runner = Fake::new(status);
        assert_eq!(
            mutants_command(&root, quarter, part, &runner),
            Ok("tested".to_owned())
        );
        let [build, call] = runner
            .calls()
            .try_into()
            .map_err(|calls| format!("{calls:?}"))?;
        // The SDK's tests look for `whisper` where the mutants are built.
        let target = format!("--target-dir={}", root.join("target/mutants").display());
        assert_eq!(build[..4], ["cargo", "build", "--package=whisper", &target]);
        assert_eq!(call[..3], ["cargo", "mutants", "--workspace"]);
        assert!(call.contains(&format!("--cargo-arg={target}")), "{call:?}");
        // Both build the same, or the second would build all of it anew.
        assert!(build.contains(&"--config=profile.dev.debug=false".to_owned()));
        for expected in [
            "--cargo-arg=--config=profile.dev.debug=false",
            "--test-tool=nextest",
            "--cargo-test-arg=--fail-fast",
            "--cap-lints=true",
            "--copy-vcs=true",
            "--build-timeout=600",
            "--sharding=round-robin",
        ] {
            assert!(call.iter().any(|arg| arg == expected), "{expected}");
        }
        let after = |name: &str| -> Vec<String> {
            call.windows(2)
                .filter(|pair| pair[0] == name)
                .map(|pair| pair[1].clone())
                .collect()
        };
        // `cargo mutants` counts from 0.
        assert_eq!(after("--shard"), ["2/5"]);
        assert_eq!(after("--file"), mutated_files(&root, quarter)?);
        let folder = ["mutants.out.parts", "quarter-2", "part-3-of-5"]
            .iter()
            .fold(root.clone(), |folder, name| folder.join(name));
        assert_eq!(after("--output"), [folder.to_string_lossy()]);
        assert!(folder.is_dir());
    }
    Ok(())
}

/// [`SOURCES`] with the npm project whose packages tests build plugins with.
fn with_npm(name: &str) -> Result<std::path::PathBuf, String> {
    let lock = "crates/whisper/tests/fixtures/sdk/assemblyscript/package-lock.json";
    let files: Vec<(&str, &[u8])> = SOURCES
        .into_iter()
        .chain([(lock, b"{}".as_slice())])
        .collect();
    temp_workspace(name, &files)
}

#[test]
fn the_packages_that_tests_need_are_installed_first() -> Result<(), String> {
    let root = with_npm("mutants-npm")?;
    let (quarter, part): (Quarter, Part) = ("1".parse()?, "1/1".parse()?);
    let works = Fake::new(|_, _| out(0, "tested"));
    assert!(mutants_command(&root, quarter, part, &works).is_ok());
    let calls = works.calls();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(calls[0][0].starts_with("npm"), "{calls:?}");
    assert_eq!(calls[0][1], "ci");
    // Without them, nothing is tested.
    let fails = Fake::new(|program, _| out(i32::from(program.starts_with("npm")), ""));
    let error = mutants_command(&root, quarter, part, &fails)
        .err()
        .unwrap_or_default();
    assert!(
        error.contains("ci --no-audit") && error.contains("boom"),
        "{error}"
    );
    assert_eq!(fails.calls().len(), 1);
    Ok(())
}

fn missing(program: &str, _: &[&str]) -> Result<ToolOutput, ToolError> {
    Err(ToolError::NotFound {
        program: program.into(),
    })
}

#[test]
fn a_part_that_could_not_be_tested_is_an_error() -> Result<(), String> {
    let root = temp_workspace("mutants-fail", &SOURCES)?;
    let quarter: Quarter = "1".parse()?;
    let part: Part = "1/1".parse()?;
    let error = |root: &Path, runner: &Fake| {
        mutants_command(root, quarter, part, runner)
            .err()
            .unwrap_or_default()
    };
    // 4: the tests of the unchanged code failed.
    let failed = error(
        &root,
        &Fake::new(|_, args| out(if args[0] == "build" { 0 } else { 4 }, "")),
    );
    assert!(
        failed.contains("cargo mutants") && failed.contains("boom"),
        "{failed}"
    );
    assert!(error(&root, &Fake::new(|_, _| out(1, ""))).contains("cargo build"));
    for runner in [
        Fake::new(missing),
        Fake::new(|program, args| match args {
            ["build", ..] => out(0, ""),
            _ => missing(program, args),
        }),
    ] {
        assert!(error(&root, &runner).contains("not found"));
    }
    let works = Fake::new(|_, _| out(0, ""));
    let no_sources = temp_workspace("mutants-no-sources", &[("crates/a/Cargo.toml", b"")])?;
    assert!(error(&no_sources, &works).contains("no source files"));
    let no_crates = temp_workspace("mutants-no-crates", &[("README.md", b"")])?;
    assert!(error(&no_crates, &works).contains("could not be read"));
    let blocked: Vec<(&str, &[u8])> = SOURCES
        .into_iter()
        .chain([("mutants.out.parts", b"a file".as_slice())])
        .collect();
    let blocked = temp_workspace("mutants-blocked", &blocked)?;
    assert!(error(&blocked, &works).contains("could not be made"));
    assert_eq!(works.calls(), Vec::<Vec<String>>::new());
    Ok(())
}
