//! Content with a mistake is never served by a running server, which says what `whisper validate` would say
//! (specs/039-live-content-updates US3; FR-010, FR-012, SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;

use crate::living::{Way, bring, living, taken_up};
use crate::process::text;
use crate::site_repository::{ONE, Site, assert_status};

const INVALID: &str = "the content of a commit is invalid, and is not served";
const FILE: &str = "content/posts/new.md";

fn post(front: &str, body: &str) -> String {
    format!(
        "---\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n{front}\n---\n{body}\n"
    )
}

/// What `whisper validate` says about the repository of the server of `site`, a line for each part.
fn validated(site: &Site) -> Vec<String> {
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, 78);
    let said = text(&output.stderr);
    // Notices and what the whole report ends with are about more than the problems.
    let from = said.find("error[").unwrap();
    let problems = said.get(from..).unwrap().split("notice[").next().unwrap();
    let lines = problems.lines().filter(|line| !line.starts_with("error: "));
    // It names files with their whole path, and the server as the repository does.
    let parts = lines.map(|line| match line.strip_prefix("  --> ") {
        Some(file) => file.rsplit(['/', '\\']).next().unwrap_or(file),
        None => line,
    });
    parts.map(str::to_owned).collect()
}

#[test]
fn each_sort_of_mistake_waits_until_it_is_repaired() {
    let site = Site::new(ONE);
    let old = post("title: Old", "Old.");
    let page = "---\ntitle: Above\nauthor: ana\nstatus: published\n---\nHi\n";
    let below = page.replace("Above", "Below\nparent: above");
    site.commit(
        "main",
        &[
            ("content/posts/old.md", old.as_bytes()),
            ("content/pages/above.md", page.as_bytes()),
            ("content/pages/below.md", below.as_bytes()),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let server = living(&site);
    let mistakes: [(&str, &str, String); 6] = [
        ("front matter", FILE, "---\ntitle: [\n---\n".to_owned()),
        ("a field", FILE, post("title: New\ncolor: red", "New.")),
        (
            "a term",
            FILE,
            post("title: New\ncategories: [boats]", "New."),
        ),
        (
            "a file that is not there",
            FILE,
            post(
                "title: New\nfeatured_image: { file: no.svg, alt: No }",
                "New.",
            ),
        ),
        // These two are between this file and one that did not change.
        (
            "the address of another",
            FILE,
            post("title: New\nslug: old", "New."),
        ),
        (
            "a page above that is gone",
            "content/pages/above.md",
            page.replace("Above\n", "Above\nslug: sail\n")
                .replace("published", "gone"),
        ),
    ];
    let mut told = 0;
    for (number, (what, path, mistake)) in mistakes.iter().enumerate() {
        // The commit before it is valid, and is not served either.
        let title = format!("title: Between {number}");
        let between = post(&title, "Between.");
        site.commit("main", &[("content/posts/between.md", between.as_bytes())]);
        let commit = bring(&site, Way::GitPull, &[(path, mistake.as_bytes())]);
        let log = server.log_with(&[INVALID, &format!("commit={commit}")]);
        told += 1;
        assert_eq!(log.matches(INVALID).count(), told, "{what}: {log}");
        // Each part of the report is in a line about this commit.
        let parts = validated(&site);
        let has = |log: &str, part: &String| {
            let escaped = part.replace('"', "\\\"");
            let mut lines = log.lines().filter(|line| line.contains(&commit));
            lines.any(|line| line.contains("problem=") && line.contains(&escaped))
        };
        let log = server.log_when(|log| parts.iter().all(|part| has(log, part)));
        let missing: Vec<_> = parts.iter().filter(|part| !has(&log, part)).collect();
        assert!(missing.is_empty(), "{what}: {missing:?} in {log}");
        let shown = server.get("/2026/01/02/between/");
        assert!(!shown.text().contains(&title["title: ".len()..]), "{what}");

        let repaired = if *path == FILE {
            post("title: New", "New.")
        } else {
            page.to_owned()
        };
        let repaired = bring(&site, Way::GitPull, &[(path, repaired.as_bytes())]);
        taken_up(&server, &repaired);
        let shown = server.get("/2026/01/02/between/").text();
        assert!(shown.contains(&title["title: ".len()..]), "{what}: {shown}");
    }
    server.stop();
}

#[test]
fn a_commit_with_many_mistakes_does_not_fill_the_log() {
    let site = Site::new(ONE);
    let server = living(&site);
    let mistake = post("title: New\ncolor: red", "New.");
    let paths: Vec<String> = (0..30)
        .map(|number| format!("content/posts/p{number}.md"))
        .collect();
    let files: Vec<(&str, &[u8])> = { paths.iter() }
        .map(|path| (path.as_str(), mistake.as_bytes()))
        .collect();
    let commit = bring(&site, Way::GitPull, &files);
    let log = server.log_with(&["there are more problems"]);
    let of = |part: &str| {
        let lines = log
            .lines()
            .filter(|line| line.contains(part) && line.contains(&commit));
        lines.count()
    };
    assert_eq!(of("problem="), 20, "{log}");
    let more = log
        .lines()
        .find(|line| line.contains("there are more problems"))
        .unwrap();
    let total = log.lines().find(|line| line.contains(INVALID)).unwrap();
    let number = |line: &str, name: &str| -> usize {
        let (_, rest) = line.split_once(name).unwrap();
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().unwrap()
    };
    assert_eq!(
        number(more, "more="),
        number(total, "problems=") - 20,
        "{log}"
    );
    // Five more looks say nothing more.
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(server.log().matches("problem=").count(), 20);
    let copy = site.repository().join("content/posts/p7.md");
    assert!(fs::exists(copy).unwrap());
    assert_eq!(server.get("/").status, 200);
    server.stop();
}
