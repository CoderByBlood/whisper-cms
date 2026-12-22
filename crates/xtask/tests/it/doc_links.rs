//! The documentation holds together: each link leads to a file or folder that is there, and to a
//! heading that is there, and each `docs/…` path that the text or the code names exists.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_owned()
}

/// Every file below `folder` with one of the `endings`, but not in hidden folders, which tools make.
fn files(folder: &Path, endings: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let hidden = path.file_name().unwrap().to_string_lossy().starts_with('.');
            if !hidden {
                found.extend(files(&path, endings));
            }
        } else if endings
            .iter()
            .any(|ending| path.extension().is_some_and(|own| own == *ending))
        {
            found.push(path);
        }
    }
    found
}

/// The lines of `text` outside fenced code.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut fenced = false;
    text.lines().filter(move |line| {
        let fence = line.trim_start().starts_with("```");
        fenced ^= fence;
        !fenced && !fence
    })
}

/// `line` without its inline code, whose brackets are no links.
fn without_code(line: &str) -> String {
    line.split('`').step_by(2).collect()
}

/// The targets of the links of `text` that lead to a place in the repository.
fn links(text: &str) -> Vec<String> {
    prose(text)
        .flat_map(|line| {
            without_code(line)
                .split("](")
                .skip(1)
                .filter_map(|rest| rest.split([')', ' ']).next().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .filter(|target| !target.contains("://") && !target.starts_with("mailto:"))
        .collect()
}

/// The anchors that GitHub gives the headings of `text`.
fn anchors(text: &str) -> BTreeSet<String> {
    let mut anchors = BTreeSet::new();
    for heading in prose(text).filter(|line| line.starts_with('#')) {
        let anchor: String = heading
            .trim_start_matches('#')
            .trim()
            .to_lowercase()
            .chars()
            .filter(|one| one.is_alphanumeric() || matches!(one, ' ' | '-' | '_'))
            .map(|one| if one == ' ' { '-' } else { one })
            .collect();
        let again = (1..).map(|number| format!("{anchor}-{number}"));
        let free = std::iter::once(anchor.clone())
            .chain(again)
            .find(|one| !anchors.contains(one));
        anchors.extend(free);
    }
    anchors
}

/// What is wrong with the link to `target` in `text`, the file at `path`.
fn broken(path: &Path, text: &str, target: &str) -> Option<&'static str> {
    let (file, anchor) = target.split_once('#').unwrap_or((target, ""));
    let to = path.parent().unwrap().join(file);
    if !file.is_empty() && !to.exists() {
        return Some("is not there");
    }
    let there = if file.is_empty() {
        text.to_owned()
    } else {
        fs::read_to_string(&to).unwrap_or_default()
    };
    (!anchor.is_empty() && !anchors(&there).contains(anchor)).then_some("has no such heading")
}

/// The paths of documents below `docs/` that `text` names.
fn named(text: &str) -> Vec<&str> {
    let path = |one: char| one.is_ascii_alphanumeric() || "/._-".contains(one);
    text.split(|one| !path(one))
        .filter_map(|word| word.find("docs/").map(|at| (word, at)))
        .filter(|(word, at)| word[..*at].chars().all(|one| "./".contains(one)))
        .map(|(word, at)| word[at..].trim_end_matches('.'))
        .filter(|name| {
            [".md", ".json", ".dsl"]
                .iter()
                .any(|end| name.ends_with(end))
        })
        .collect()
}

/// The files at the top of the repository with one of the `endings`.
fn top(endings: &[&str]) -> Vec<PathBuf> {
    fs::read_dir(root())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|own| endings.iter().any(|ending| own == *ending))
        })
        .collect()
}

#[test]
fn every_link_of_the_documentation_leads_somewhere() {
    let mut documents = top(&["md"]);
    for folder in ["docs", "specs"] {
        documents.extend(files(&root().join(folder), &["md"]));
    }
    let mut wrong = Vec::new();
    for path in documents {
        let text = fs::read_to_string(&path).unwrap();
        for target in links(&text) {
            if let Some(why) = broken(&path, &text, &target) {
                wrong.push(format!("{}: {target} {why}", path.display()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_document_that_is_named_exists() {
    let root = root();
    let mut sources = top(&["md", "toml"]);
    for folder in ["docs", ".specify", ".claude/skills", ".github", ".config"] {
        sources.extend(files(&root.join(folder), &["md", "toml", "yml", "dsl"]));
    }
    for entry in fs::read_dir(root.join("crates")).unwrap() {
        let source = entry.unwrap().path().join("src");
        if source.is_dir() {
            sources.extend(files(&source, &["rs"]));
        }
    }
    let mut wrong = Vec::new();
    for path in sources {
        let text = fs::read_to_string(&path).unwrap();
        for name in named(&text) {
            if !root.join(name).exists() {
                wrong.push(format!("{}: {name}", path.display()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn links_names_and_headings_are_recognized() {
    let text = "# A `b`: c\n## Twice\n## Twice\nSee [x](a.md#b), [y](https://e.org) and `[z](no.md)`.\n\
                ```\n# no\n[w](no.md)\n```\n[v](#twice-1), docs/a.md. ../docs/b.json, my-docs/c.md";
    assert_eq!(links(text), ["a.md#b", "#twice-1"]);
    let found: Vec<_> = anchors(text).into_iter().collect();
    assert_eq!(found, ["a-b-c", "twice", "twice-1"]);
    assert_eq!(named(text), ["docs/a.md", "docs/b.json"]);
    let here = root().join("README.md");
    assert_eq!(broken(&here, text, "#twice"), None);
    assert_eq!(broken(&here, text, "#thrice"), Some("has no such heading"));
    assert_eq!(broken(&here, text, "nowhere.md"), Some("is not there"));
    assert_eq!(broken(&here, text, "docs"), None);
}
