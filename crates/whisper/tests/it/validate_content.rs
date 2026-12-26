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
    let output = sandbox.run(&["init", "--admin", "ana", "--no-theme", "site"], &[])?;
    if output.status.code() == Some(0) {
        let repository = sandbox.work().join("site").join("repository");
        // Without a language, there would be a notice after the problems.
        let toml = repository.join("site.toml");
        let settings = fs::read_to_string(&toml).map_err(|e| e.to_string())?;
        let settings = settings.replacen("[site]\n", "[site]\nlanguage = \"en\"\n", 1);
        fs::write(toml, settings).map_err(|e| e.to_string())?;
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

const TOML_POST: &str = "+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n+++\nBody\n";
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
        serde_json::json!({ "posts": 2, "pages": 1, "custom": {}, "patterns": 0 })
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
        "+++\ntitle = \"Past\"\nauthor = \"ana\"\nstatus = \"scheduled\"\ndate = 2001-01-01T00:00:00Z\n+++\n",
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

const TYPES: &str =
    "\n[types.recipes]\nname = \"Recipes\"\n\n[types.docs]\nname = \"Docs\"\nhierarchical = true\n";

/// Adds `extra` to the end of the site's `site.toml`.
#[expect(clippy::unwrap_used, reason = "test helper: a failure fails the test")]
fn declare(repository: &Path, extra: &str) {
    let file = repository.join("site.toml");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text + extra).unwrap();
}

#[test]
fn items_of_declared_types_are_checked_and_counted_by_kind() {
    let (sandbox, repository) = initialized().unwrap();
    declare(&repository, TYPES);
    write(&repository, "posts/hello.md", TOML_POST);
    write(&repository, "recipes/2026/soup.md", TOML_POST);
    write(&repository, "recipes/stew.md", YAML_POST);
    write(&repository, "docs/intro.md", ABOUT);
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(
        stdout.contains("\nchecked 1 post, 0 pages, 1 docs, and 2 recipes\n"),
        "{stdout}"
    );
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        report["content"],
        serde_json::json!({ "posts": 1, "pages": 0, "custom": { "docs": 1, "recipes": 2 }, "patterns": 0 })
    );
}

#[test]
fn custom_type_problems_are_reported_where_they_are_in_both_formats() {
    let (sandbox, repository) = initialized().unwrap();
    declare(&repository, TYPES);
    let events = write(&repository, "events/launch.md", ABOUT);
    let near = write(&repository, "recipe/soup.md", ABOUT);
    let sticky = write(
        &repository,
        "docs/intro.md",
        "+++\ntitle = \"Intro\"\nauthor = \"ana\"\nsticky = true\n+++\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stdout}");
    for expected in [
        "error[unexpected-file]: ".to_owned(),
        format!("  --> {}\n", events.display()),
        format!("  --> {}\n", near.display()),
        "did you mean `recipes`?".to_owned(),
        "[types.events]".to_owned(),
        format!(
            "error[field-of-other-kind]: `sticky` is a field of dated items, and `docs` is not dated\n  --> {}:4:1\n",
            sticky.display()
        ),
        "`hierarchical` of `[types.docs]`".to_owned(),
        "error: content is invalid (3 problems in 3 files)\n".to_owned(),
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
    assert_eq!(
        codes,
        ["field-of-other-kind", "unexpected-file", "unexpected-file"]
    );
}

#[test]
fn a_reserved_or_invalid_type_is_a_configuration_problem() {
    let (sandbox, repository) = initialized().unwrap();
    declare(
        &repository,
        "\n[types.taxonomies]\nname = \"Terms\"\n\n[types.Recipes]\nname = \"Recipes\"\n",
    );
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(stderr.contains("error[reserved-name]: "), "{stderr}");
    assert!(stderr.contains("types.taxonomies"), "{stderr}");
    assert!(stderr.contains("error[invalid-value]: "), "{stderr}");
    assert!(stderr.contains("use `recipes`"), "{stderr}");
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let settings: Vec<&str> = report["files"][0]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| problem["setting"].as_str().unwrap())
        .collect();
    // In the order of the file's lines.
    assert_eq!(settings, ["types.taxonomies", "types.Recipes"]);
}

/// `servings`, an integer of 1 to 50, and `cuisine`, a choice, both required, for recipes.
const FIELDS: &str = "\n[fields.recipes.servings]\ntype = \"integer\"\nrequired = true\nmin = 1\nmax = 50\n\n\
    [fields.recipes.cuisine]\ntype = \"choice\"\nvalues = [\"thai\", \"french\"]\nrequired = true\n";

/// A recipe in `format` (`toml` or `yaml`) giving `fields` under `fields`, and `top` at the top
/// of its front matter.
fn recipe(format: &str, fields: &[(&str, &str)], top: &[(&str, &str)]) -> String {
    let (delimiter, separator, table) = if format == "toml" {
        ("+++", " = ", "[fields]\n")
    } else {
        ("---", ": ", "fields:\n")
    };
    let line =
        |indent: &str, (name, value): &(&str, &str)| format!("{indent}{name}{separator}{value}\n");
    let mut text = format!("{delimiter}\ntitle{separator}\"Soup\"\nauthor{separator}\"ana\"\n");
    text.extend(top.iter().map(|field| line("", field)));
    if !fields.is_empty() {
        text.push_str(table);
        let indent = if format == "toml" { "" } else { "  " };
        text.extend(fields.iter().map(|field| line(indent, field)));
    }
    text + delimiter + "\n"
}

/// A recipe's name, the fields it gives under `fields` and at the top, and the problem it has.
type Case = (
    &'static str,
    Vec<(&'static str, &'static str)>,
    Vec<(&'static str, &'static str)>,
    &'static str,
);

#[test]
fn custom_field_problems_are_reported_alike_in_both_formats() {
    let (sandbox, repository) = initialized().unwrap();
    declare(&repository, &format!("{TYPES}{FIELDS}"));
    let valid = [("servings", "4"), ("cuisine", "\"thai\"")];
    for format in ["toml", "yaml"] {
        write(
            &repository,
            &format!("recipes/{format}/soup-{format}.md"),
            &recipe(format, &valid, &[]),
        );
    }
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    let cases: [Case; 4] = [
        (
            "zero",
            vec![("servings", "0"), ("cuisine", "\"thai\"")],
            vec![],
            "invalid-value",
        ),
        (
            "four",
            vec![("servings", "\"four\""), ("cuisine", "\"thai\"")],
            vec![],
            "wrong-type",
        ),
        (
            "top",
            vec![("cuisine", "\"thai\"")],
            vec![("servings", "4")],
            "unknown-setting",
        ),
        ("bare", vec![("servings", "4")], vec![], "missing-setting"),
    ];
    for format in ["toml", "yaml"] {
        for (name, fields, top, _) in &cases {
            write(
                &repository,
                &format!("recipes/{format}/{name}-{format}.md"),
                &recipe(format, fields, top),
            );
        }
    }
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(
        stderr.contains("custom fields go under `fields`: move `servings` there"),
        "{stderr}"
    );
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let problems: BTreeMap<String, Vec<String>> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            let path = PathBuf::from(file["path"].as_str().unwrap());
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let codes = file["problems"]
                .as_array()
                .unwrap()
                .iter()
                .map(|problem| problem["code"].as_str().unwrap().to_owned())
                .collect();
            (name, codes)
        })
        .collect();
    let expected: BTreeMap<String, Vec<String>> = ["toml", "yaml"]
        .iter()
        .flat_map(|format| {
            cases.iter().map(move |(name, _, top, code)| {
                // A misplaced field is also missing from `fields`.
                let codes = if top.is_empty() {
                    vec![(*code).to_owned()]
                } else {
                    vec![(*code).to_owned(), "missing-setting".to_owned()]
                };
                (format!("{name}-{format}"), codes)
            })
        })
        .collect();
    assert_eq!(problems, expected);
}

#[test]
fn address_problems_are_reported_where_they_are_in_both_formats() {
    let (sandbox, repository) = initialized().unwrap();
    declare(
        &repository,
        &format!("{TYPES}\n[permalinks]\nposts = \"/{{category}}/{{slug}}/\"\n"),
    );
    // A published post without a category, under a structure with `{category}`.
    let loose = write(&repository, "posts/hello.md", TOML_POST);
    // A page at the recipes' listing, in YAML, and a page of the shape of a date archive, and
    // one at the author base, in TOML.
    let listing = write(
        &repository,
        "pages/recipes.md",
        "---\ntitle: R\nauthor: ana\nslug: recipes\n---\n",
    );
    let year = write(
        &repository,
        "pages/year.md",
        "+++\ntitle = \"Y\"\nauthor = \"ana\"\nslug = \"2026\"\n+++\n",
    );
    let author = write(
        &repository,
        "pages/author.md",
        "+++\ntitle = \"A\"\nauthor = \"ana\"\n+++\n",
    );
    let (status, stdout, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stdout}");
    let help =
        "  = help: change the item's slug or path, or the base or structure in `site.toml`\n";
    for expected in [
        format!(
            "error[reserved-address]: `/author/` is reserved for author archives \
             (`permalinks.author_base`)\n  --> {}\n{help}",
            author.display()
        ),
        format!(
            "error[address-collision]: `/recipes/` is also the listing of `recipes`\n  --> {}:4:7\n{help}",
            listing.display()
        ),
        format!(
            "error[reserved-address]: `/2026/` has the shape of a date archive\n  --> {}:4:8\n{help}",
            year.display()
        ),
        format!(
            "error[no-address]: the post has no category and the site no default category, so \
             `{{category}}` has no value\n  --> {}\n  = help: list a category in `categories`, or \
             set `site.default_category` in `site.toml`\n",
            loose.display()
        ),
    ] {
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    assert!(stderr.ends_with("error: content is invalid (4 problems in 4 files)\n"));
    let (_, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let problems: Vec<(&str, &str, &serde_json::Value)> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|file| file["problems"].as_array().unwrap())
        .map(|problem| {
            (
                problem["code"].as_str().unwrap(),
                problem["setting"].as_str().unwrap(),
                &problem["line"],
            )
        })
        .collect();
    assert_eq!(
        problems,
        [
            ("reserved-address", "slug", &serde_json::Value::Null),
            ("address-collision", "slug", &serde_json::json!(4)),
            ("reserved-address", "slug", &serde_json::json!(4)),
            ("no-address", "categories", &serde_json::Value::Null),
        ]
    );
}

#[test]
fn mistakes_in_redirects_are_reported_at_their_entry_in_both_formats() {
    let (sandbox, repository) = initialized().unwrap();
    write(&repository, "pages/about.md", ABOUT);
    let file = repository.join("site.toml");
    let valid = fs::read_to_string(&file).unwrap();
    let redirect =
        |from: &str, to: &str| format!("\n[[redirects]]\nfrom = \"{from}\"\nto = \"{to}\"\n");
    for (redirects, code, setting) in [
        (
            redirect("/a/", "/b/") + &redirect("/b/", "/a/"),
            "redirect-loop",
            "redirects[0]",
        ),
        (
            redirect("/a/", "/b/") + &redirect("/A", "/c/"),
            "duplicate-redirect",
            "redirects[1].from",
        ),
        (redirect("/", "/b/"), "bad-redirect", "redirects[0].from"),
        (
            redirect("/a/", "http://example.net/"),
            "insecure-address",
            "redirects[0].to",
        ),
        (
            redirect("/a/", "https://me:word@example.net/"),
            "credential-in-address",
            "redirects[0].to",
        ),
        (
            redirect("/a/", "/b/") + &redirect("/About/", "/b/"),
            "redirect-hides-content",
            "redirects[1].from",
        ),
    ] {
        fs::write(&file, format!("{valid}{redirects}")).unwrap();
        let (status, _, stderr) = run(&sandbox, &["validate"]);
        assert_eq!(status, Some(78), "{code}: {stderr}");
        assert!(stderr.contains(&format!("error[{code}]: ")), "{stderr}");
        assert!(stderr.contains("site.toml"), "{stderr}");
        assert!(!stderr.contains("me:word"), "{stderr}");
        let (status, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
        assert_eq!(status, Some(78));
        let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let problems: Vec<&serde_json::Value> = report["files"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|file| file["problems"].as_array().unwrap())
            .collect();
        assert_eq!(problems.len(), 1, "{stdout}");
        assert_eq!(problems[0]["code"], code);
        assert_eq!(problems[0]["setting"], setting);
        assert!(problems[0]["help"].is_string(), "{stdout}");
    }
}

/// The TOML front matter of a post by `ana`: four lines.
const POST: &str = "+++\ntitle = \"Links\"\nauthor = \"ana\"\n+++\n";

#[test]
fn every_problem_of_a_body_is_reported_where_it_is_without_its_text() {
    let (sandbox, repository) = initialized().unwrap();
    let about = ABOUT.replace("title", "slug: about\ntitle");
    write(&repository, "pages/About.md", &about);
    let body = "Words [a](secret-gone.md) and [b](../pages/about.md).\n\
        \n\
        ![c](http://secret.example/x.png) [d](https://ana:secret@example.com/)\n\
        - [e](secret:x)\n\
        \n\
        Text <iframe src=\"https://secret.example/\"></iframe> <p onclick=\"secret()\">\n";
    let file = write(&repository, "posts/links.md", &format!("{POST}{body}"));
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stderr}");
    for (code, message, line, column) in [
        ("unknown-link", "the link names no item of the site", 5, 7),
        (
            "unknown-link",
            "the link differs from `content/pages/About.md` in capitals",
            5,
            31,
        ),
        (
            "insecure-address",
            "the address must not use `http://` for what the page loads by itself",
            7,
            1,
        ),
        (
            "credential-in-address",
            "the address must not contain a user name or password",
            7,
            35,
        ),
        (
            "bad-link",
            "the address does not start with `https:`, `http:`, `mailto:`, or `tel:`",
            8,
            3,
        ),
        ("html-not-permitted", "`<iframe>` is not permitted", 10, 6),
    ] {
        let expected = format!(
            "error[{code}]: {message}\n  --> {}:{line}:{column}\n",
            file.display()
        );
        assert!(stderr.contains(&expected), "{expected}\nin\n{stderr}");
    }
    assert!(stderr.contains("the attribute `onclick` is never permitted"));
    assert!(!stderr.contains("secret"), "{stderr}");
    let (status, stdout, _) = run(&sandbox, &["validate", "--format", "json"]);
    assert_eq!(status, Some(78));
    assert!(!stdout.contains("secret"), "{stdout}");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let problems = report["files"][0]["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 7, "{problems:?}");
    assert!(problems.iter().all(|problem| problem["help"].is_string()));
}

#[test]
fn a_site_permits_more_html_and_a_body_over_a_limit_is_refused() {
    let (sandbox, repository) = initialized().unwrap();
    let body = "<nav class=\"x\">Here</nav>\n";
    write(&repository, "posts/nav.md", &format!("{POST}{body}"));
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(stderr.contains("`<nav>` is not permitted"), "{stderr}");
    let file = repository.join("site.toml");
    let toml = fs::read_to_string(&file).unwrap();
    let html = "\n[html]\nattributes = [\"class\"]\n[html.elements]\nnav = []\n";
    fs::write(&file, format!("{toml}{html}")).unwrap();
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    let never = html.replace("nav =", "script =");
    fs::write(&file, format!("{toml}{never}")).unwrap();
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(
        stderr.contains("`html.elements.script` can never be permitted"),
        "{stderr}"
    );
    fs::write(&file, toml).unwrap();
    let deep = format!("{POST}{} deep\n", ">".repeat(101));
    write(&repository, "posts/nav.md", &deep);
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78));
    assert!(
        stderr
            .contains("error[too-complex]: the body has more than 100 elements inside each other"),
        "{stderr}"
    );
}

/// specs/032-default-theme FR-036: what an item asks for is compared with what the theme offers, and it is a warning.
#[test]
fn a_template_that_the_theme_does_not_offer_is_a_warning_with_those_that_it_does() {
    let (sandbox, repository) = initialized().unwrap();
    let asking = |template: &str| {
        let line = format!("author: ana\ntemplate: {template}\n---\n");
        write(
            &repository,
            "pages/about.md",
            &ABOUT.replace("author: ana\n---\n", &line),
        )
    };
    asking("wide");
    // Without a theme, nobody knows.
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert!(!stderr.contains("template-not-offered"), "{stderr}");
    let (status, _, stderr) = run(&sandbox, &["theme", "add"]);
    assert_eq!(status, Some(0), "{stderr}");
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(0), "{stderr}");
    // The folders above can have a short name on Windows.
    let file: PathBuf = ["repository", "content", "pages", "about.md"]
        .iter()
        .collect();
    let file = file.display().to_string();
    for part in ["template-not-offered", "`wide`", "`landing`", &file] {
        assert!(stderr.contains(part), "{part}: {stderr}");
    }
    asking("landing");
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(
        (status, stderr.contains("template-not-offered")),
        (Some(0), false)
    );
    // What no template can be called is a problem of the item.
    asking("../wide");
    let (status, _, stderr) = run(&sandbox, &["validate"]);
    assert_eq!(status, Some(78), "{stderr}");
    assert!(stderr.contains("`template`"), "{stderr}");
}
