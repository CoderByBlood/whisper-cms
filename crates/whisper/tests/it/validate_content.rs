//! Process tests of `whisper validate` on content (specs/009-posts-and-pages
//! contracts/whisper-cli.md; SC-002, FR-014 to FR-016, FR-020).

use crate::process;
use crate::site;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use process::text;
use site::Sandbox;

/// A sandbox with a site at `work/site` made by `whisper init --admin ana`, and its repository.
fn initialized() -> Result<(Sandbox, PathBuf), String> {
    let sandbox = Sandbox::new().map_err(|e| e.to_string())?;
    let output = sandbox.run(&["init", "--admin", "ana", "site"], &[])?;
    if output.status.code() == Some(0) {
        let repository = sandbox.work().join("site").join("repository");
        Ok((sandbox, repository))
    } else {
        Err(text(&output.stderr))
    }
}

/// Writes `text` at `content/<path>` in `repository`.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn write(repository: &Path, path: &str, text: &str) -> PathBuf {
    let file = path
        .split('/')
        .fold(repository.join("content"), |file, part| file.join(part));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    file
}

/// Every file under `folder` and its bytes.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    files
}

const TOML_POST: &str = "+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17\n+++\nBody\n";
const YAML_POST: &str = "---\ntitle: Second\nauthor: ana\n---\nBody\n";
const ABOUT: &str = "---\ntitle: About\nauthor: ana\n---\n";

/// Runs `whisper` with `args`, giving its exit status, standard output, and standard error.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn run(sandbox: &Sandbox, args: &[&str]) -> (Option<i32>, String, String) {
    let output = sandbox.run(args, &[]).unwrap();
    (
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr),
    )
}

#[test]
fn a_valid_site_counts_its_posts_and_pages() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "posts/2026/hello.md", TOML_POST);
    write(&repository, "posts/second.md", YAML_POST);
    write(&repository, "pages/about.md", ABOUT);
    write(&repository, "posts/.draft.md", "not checked");
    let before = snapshot(&repository);
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(
        stdout.contains("\nchecked 2 posts and 1 page\nconfiguration is valid\n"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("hello.md"),
        "valid content files are never listed: {stdout}"
    );
    let (status, stdout, _) = run(
        &sandbox,
        &["validate", "--site", "site/repository", "--format", "json"],
    );
    assert_eq!(status, Some(0));
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        report["content"],
        serde_json::json!({ "posts": 2, "pages": 1 })
    );
    assert_eq!(snapshot(&repository), before);
}

#[test]
fn content_problems_are_reported_where_they_are_in_both_formats() {
    let (sandbox, repository) = initialized().unwrap();
    let hello = write(
        &repository,
        "posts/hello.md",
        "+++\ntitle = \"A\"\nauthor = \"ana\"\nslug = \"same\"\n+++\n",
    );
    write(
        &repository,
        "posts/other.md",
        "---\ntitle: B\nauthor: ana\nslug: same\n---\n",
    );
    let zoe = write(
        &repository,
        "posts/zoe.md",
        "---\ntitle: C\nauthor: zoe\n---\n",
    );
    let bad = write(
        &repository,
        "pages/bad.md",
        "+++\ntitle = \"D\"\nauthor = \"ana\"\nsticky = true\n+++\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stdout}");
    for expected in [
        format!(
            "error[field-of-other-kind]: `sticky` is a field of posts, not pages\n  --> {}:4:1\n",
            bad.display()
        ),
        format!(
            "error[duplicate-slug]: the slug `same` is also used by `content/posts/other.md`\n  --> {}:4:8\n",
            hello.display()
        ),
        format!(
            "error[unknown-author]: `author` names `zoe`, who is not an admin in the policy\n  --> {}:3:9\n",
            zoe.display()
        ),
        "error: content is invalid (4 problems in 4 files)\n".to_owned(),
    ] {
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    assert!(stderr.ends_with("error: content is invalid (4 problems in 4 files)\n"));
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["valid"], false);
    assert_eq!(report["content"], serde_json::Value::Null);
    let codes: Vec<&str> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| problem["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "field-of-other-kind",
            "duplicate-slug",
            "duplicate-slug",
            "unknown-author"
        ]
    );
}

#[test]
fn paths_that_differ_only_in_composed_form_are_refused_where_both_can_exist() {
    let (sandbox, repository) = initialized().unwrap();
    write(
        &repository,
        "posts/caf\u{e9}.md",
        "---\ntitle: A\nauthor: ana\nslug: a\n---\n",
    );
    write(
        &repository,
        "posts/cafe\u{301}.md",
        "+++\ntitle = \"B\"\nauthor = \"ana\"\nslug = \"b\"\n+++\n",
    );
    let posts = fs::read_dir(repository.join("content").join("posts"))
        .unwrap()
        .count();
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    if posts == 2 {
        assert_eq!(status, Some(78));
        assert_eq!(
            stderr.matches("error[duplicate-path]").count(),
            2,
            "{stderr}"
        );
    } else {
        // This file system stores both names as one file.
        assert_eq!(status, Some(0), "{stderr}");
    }
}

#[test]
fn hierarchy_problems_are_at_the_parent_field_with_their_fix() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "pages/about.md", ABOUT);
    let team = write(
        &repository,
        "pages/about/team.md",
        "+++\ntitle = \"Team\"\nauthor = \"ana\"\nparent = \"abuot\"\n+++\n",
    );
    write(
        &repository,
        "pages/a.md",
        "---\ntitle: A\nauthor: ana\nparent: b\n---\n",
    );
    let b = write(
        &repository,
        "pages/b.md",
        "---\ntitle: B\nauthor: ana\nparent: a\n---\n",
    );
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    for expected in [
        format!(
            "error[unknown-parent]: `parent` names `abuot`, which is not a page\n  --> {}:4:10\n  = help: did you mean `about`?\n",
            team.display()
        ),
        format!(
            "error[page-cycle]: the page is its own ancestor: a → b → a\n  --> {}:4:9\n",
            b.display()
        ),
    ] {
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
}

#[test]
fn invalid_configuration_stops_before_the_content() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "posts/bad.md", "no front matter");
    fs::write(repository.join("site.toml"), "schema = 1\n").unwrap();
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    let last = stderr.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("error: configuration is invalid ("),
        "{stderr}"
    );
    assert!(!stderr.contains("bad.md"), "{stderr}");
}

#[test]
fn policy_and_content_problems_are_reported_together() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "posts/bad.md", "no front matter");
    write(
        &repository,
        "posts/zoe.md",
        "---\ntitle: C\nauthor: zoe\n---\n",
    );
    let roles = repository.join("policy").join("roles.toml");
    let mut text = fs::read_to_string(&roles).unwrap();
    text.push_str("\nunknown = 1\n");
    fs::write(&roles, text).unwrap();
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(stderr.contains("roles.toml"), "{stderr}");
    assert!(stderr.contains("error[missing-front-matter]"), "{stderr}");
    assert!(
        !stderr.contains("unknown-author"),
        "authors need a valid policy: {stderr}"
    );
    assert!(
        stderr.ends_with("error: policy and content are invalid (2 problems in 2 files)\n"),
        "{stderr}"
    );
}

#[test]
fn policy_validate_does_not_check_content() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "posts/bad.md", "no front matter");
    let (status, stdout, stderr) = run(&sandbox, &["policy", "validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(!stdout.contains("posts"), "{stdout}");
    let (_, stdout, _) = run(&sandbox, &["policy", "validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(report.get("content").is_none());
}

#[test]
fn a_scheduled_or_private_post_needs_a_date_and_a_private_page_does_not() {
    let (sandbox, repository) = initialized().unwrap();
    let scheduled = write(
        &repository,
        "posts/later.md",
        "+++\ntitle = \"Later\"\nauthor = \"ana\"\nstatus = \"scheduled\"\n+++\n",
    );
    let private = write(
        &repository,
        "posts/notes.md",
        "---\ntitle: Notes\nauthor: ana\nstatus: private\n---\n",
    );
    write(
        &repository,
        "pages/staff.md",
        "+++\ntitle = \"Staff\"\nauthor = \"ana\"\nstatus = \"private\"\n+++\n",
    );
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stderr}");
    for (file, status) in [(&scheduled, "scheduled"), (&private, "private")] {
        let expected = format!(
            "error[missing-setting]: `date` is required when `status` is `{status}`\n  --> {}:4:",
            file.display()
        );
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    assert!(!stderr.contains("staff.md"), "{stderr}");
}

#[test]
fn a_scheduled_post_whose_date_has_passed_is_valid() {
    let (sandbox, repository) = initialized().unwrap();
    write(
        &repository,
        "posts/past.md",
        "+++\ntitle = \"Past\"\nauthor = \"ana\"\nstatus = \"scheduled\"\ndate = 2001-01-01\n+++\n",
    );
    write(
        &repository,
        "pages/staff.md",
        "+++\ntitle = \"Staff\"\nauthor = \"ana\"\nstatus = \"private\"\n+++\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(stdout.contains("checked 1 post and 1 page\n"), "{stdout}");
}

const CATEGORIES: &str = "[[terms]]\npath = \"guides\"\nname = \"Guides\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\ndescription = \"All about Rust.\"\n\n[[terms]]\npath = \"news/rust\"\nname = \"Rust news\"\n";

#[test]
fn categories_tags_and_term_files_are_checked() {
    let (sandbox, repository) = initialized().unwrap();
    write(
        &repository,
        "taxonomies/categories.toml",
        &CATEGORIES.replace("news/rust", "news"),
    );
    write(
        &repository,
        "posts/hello.md",
        "+++\ntitle = \"A\"\nauthor = \"ana\"\ncategories = [\"rust\", \"guides\"]\ntags = [\"release\"]\n+++\n",
    );
    write(
        &repository,
        "posts/second.md",
        "---\ntitle: B\nauthor: ana\ntags: [release, news]\n---\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(stdout.contains("2 posts"), "{stdout}");
    // Then one problem of each kind.
    let categories = write(&repository, "taxonomies/categories.toml", CATEGORIES);
    let tags = write(&repository, "taxonomies/colours.toml", "");
    let hello = write(
        &repository,
        "posts/hello.md",
        "+++\ntitle = \"A\"\nauthor = \"ana\"\ncategories = [\"guide\", \"rust\"]\ntags = [\"a/b\"]\n+++\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stdout}");
    for expected in [
        format!(
            "error[wrong-kind]: `tags` is flat, so its term `a/b` cannot be below another\n  --> {}:5:9\n",
            hello.display()
        ),
        format!(
            "error[missing-parent]: `news/rust` is below `news`, which this file does not define\n  --> {}:11:8\n",
            categories.display()
        ),
        format!(
            "error[unexpected-file]: `colours` is not a taxonomy of the site\n  --> {}\n",
            tags.display()
        ),
    ] {
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    // Once the file check passes, the references are checked against the terms.
    write(
        &repository,
        "posts/hello.md",
        "+++\ntitle = \"A\"\nauthor = \"ana\"\ncategories = [\"guide\", \"rust\"]\n+++\n",
    );
    fs::remove_file(&tags).unwrap();
    write(
        &repository,
        "taxonomies/categories.toml",
        &format!("{CATEGORIES}\n[[terms]]\npath = \"news\"\nname = \"News\"\n"),
    );
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    for expected in [
        format!(
            "error[unknown-term]: `categories` names `guide`, which is not a term of `categories`\n  --> {}:4:15\n",
            hello.display()
        ),
        "did you mean `guides`?".to_owned(),
        "error[ambiguous-term]: `rust` could name any of `guides/rust`, `news/rust`".to_owned(),
    ] {
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let codes: Vec<&str> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| problem["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["unknown-term", "ambiguous-term"]);
}
