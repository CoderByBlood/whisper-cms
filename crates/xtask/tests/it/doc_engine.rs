//! What describes the present system does not name an engine of the content index that is gone
//! (AD-118, specs/030-site-search research R16).

use std::fs;
use std::path::Path;
use std::process::Command;

/// The records of how finished features were built and decided.
const RECORDS: [&str; 4] = ["plan.md", "tasks.md", "progress.md", "research.md"];

/// Files that may name it: what is new and old, what the core must not use, and this test.
const ALLOWED: [&str; 3] = [
    "docs/changelog.md",
    "crates/xtask/banned-core-crates.toml",
    "crates/xtask/tests/it/doc_engine.rs",
];

const DECISIONS: &str = "docs/arc42/09_architecture_decisions.md";

/// Whether the file at `path` tells history.
fn is_record(path: &str) -> bool {
    path.strip_prefix("specs/").is_some_and(|rest| {
        rest.starts_with("030-") || RECORDS.iter().any(|name| rest.ends_with(name))
    }) || ALLOWED.contains(&path)
}

/// The lines of `text`, the file at `path`, that name the old engine, without the two decisions that
/// tell its history.
fn named(path: &str, text: &str) -> Vec<String> {
    let mut told = false;
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            if path == DECISIONS && line.starts_with("## ") {
                told = line.contains("AD-051") || line.contains("AD-118");
            }
            !told && line.to_lowercase().contains("redb")
        })
        .map(|(at, line)| format!("{path}:{}: {line}", at + 1))
        .collect()
}

#[test]
fn only_history_names_the_old_engine_of_the_index() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let listed = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(listed.status.success());
    let listed = String::from_utf8(listed.stdout).unwrap();
    let paths: Vec<&str> = listed.split_terminator('\0').collect();
    assert!(paths.contains(&DECISIONS), "{} files", paths.len());
    let found: Vec<String> = paths
        .into_iter()
        .filter(|path| !is_record(path))
        .filter_map(|path| Some((path, fs::read_to_string(root.join(path)).ok()?)))
        .flat_map(|(path, text)| named(path, &text))
        .collect();
    assert_eq!(found, Vec::<String>::new(), "\n{}", found.join("\n"));
}

#[test]
fn a_name_in_a_description_is_found_and_one_in_history_is_not() {
    let decisions = "## 9.1 AD-050\nredb\n## 9.2 AD-051\nredb\n## 9.3 AD-052\nRedbIndex\n";
    assert_eq!(
        named(DECISIONS, decisions),
        [
            format!("{DECISIONS}:2: redb"),
            format!("{DECISIONS}:6: RedbIndex")
        ]
    );
    assert_eq!(named("a.md", decisions).len(), 3);
    assert!(is_record("specs/010-content-index/research.md"));
    assert!(!is_record("specs/010-content-index/spec.md"));
    assert!(!is_record("docs/plan.md"));
}
