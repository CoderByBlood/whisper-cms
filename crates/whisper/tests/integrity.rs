//! Process tests of `whisper integrity` (specs/007-git-repository-access/contracts/whisper-cli.md;
//! FR-008, FR-009, SC-003, SC-005; research R10).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

#[path = "support/process.rs"]
#[expect(
    dead_code,
    reason = "these tests run whisper with their own environment, not `run`"
)]
mod process;
#[path = "support/site_repository.rs"]
#[expect(dead_code, reason = "these tests use only part of the fixture")]
mod site_repository;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use process::{command, text};
use site_repository::{Site, TWO, assert_status, short};

/// Every file under `root` and its bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap_or_default());
            }
        }
    }
    files
}

/// A site with two environments, pulled.
fn pulled() -> Site {
    let site = Site::new(TWO);
    assert_status(&site.pull(&[]), 0);
    site
}

/// `whisper integrity args`, asserting it changed no file under the site directory.
fn integrity(site: &Site, args: &[&str]) -> std::process::Output {
    let directory = site.work.join("site");
    let before = snapshot(&directory);
    let mut all = vec!["integrity"];
    all.extend(args);
    let output = site.whisper(&all, &[], None);
    assert_eq!(snapshot(&directory), before, "integrity changed a file");
    output
}

/// The `kind` of each problem in the JSON report of `output`.
fn kinds(output: &std::process::Output) -> Vec<String> {
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json.get("format"), Some(&serde_json::json!(1)));
    let mut kinds: Vec<String> = json
        .get("problems")
        .and_then(serde_json::Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|problem| problem.get("kind").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .collect();
    kinds.sort();
    kinds
}

#[test]
fn a_sound_repository_is_reported_in_text_and_json() {
    let site = pulled();
    let head = site.head("main");
    let output = integrity(&site, &[]);
    assert_status(&output, 0);
    assert_eq!(
        text(&output.stdout),
        format!(
            "production  main     {c}\n\
             staging     staging  {c}\n\
             checked out: main {c}\n\
             the repository is sound\n",
            c = short(&head)
        )
    );
    let output = integrity(&site, &["--format", "json"]);
    assert_status(&output, 0);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["sound"], true);
    // A detached HEAD has no branch checked out.
    site.git
        .run(
            &site.repository(),
            &["update-ref", "--no-deref", "HEAD", &head],
        )
        .unwrap();
    let output = integrity(&site, &[]);
    assert!(
        !text(&output.stdout).contains("checked out:"),
        "{}",
        text(&output.stdout)
    );
    let detached: serde_json::Value =
        serde_json::from_slice(&integrity(&site, &["--format", "json"]).stdout).unwrap();
    assert_eq!(detached["checked_out"], serde_json::Value::Null);
    assert_eq!(json["heads"][1]["environment"], "staging");
    assert_eq!(json["heads"][1]["commit"], head.as_str());
    assert_eq!(json["checked_out"]["branch"], "main");
    assert_eq!(json["problems"], serde_json::json!([]));
}

#[test]
fn working_copy_and_branch_problems_are_each_reported() {
    let site = pulled();
    let repository = site.repository();
    let head = site.head("main");
    let git = |args: &[&str]| site.git.run(&repository, args).unwrap();
    git(&["update-ref", "-d", "refs/heads/staging"]);
    fs::write(repository.join("index.md"), "edited\n").unwrap();
    let record = repository.join(".git/whisper/checkout");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, &head).unwrap();
    let output = integrity(&site, &[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("staging     staging  —\n"), "{stdout}");
    assert!(
        stdout.contains("missing branch: staging (environment staging)\n"),
        "{stdout}"
    );
    assert!(stdout.contains("changed file: index.md\n"), "{stdout}");
    assert!(
        stdout.ends_with("3 problems: the repository is not sound\n"),
        "{stdout}"
    );
    let output = integrity(&site, &["--format", "json"]);
    assert_status(&output, 65);
    assert_eq!(
        kinds(&output),
        ["changed_file", "missing_branch", "unfinished_update"]
    );
    fs::remove_file(&record).unwrap();
    git(&["update-ref", "refs/heads/staging", &head]);
    fs::write(repository.join("index.md"), "hello\n").unwrap();
    fs::remove_file(repository.join("site.toml")).unwrap();
    let output = integrity(&site, &[]);
    assert_status(&output, 78);
    git(&["checkout", "--", "site.toml"]);
    fs::remove_file(repository.join("index.md")).unwrap();
    let output = integrity(&site, &[]);
    assert_status(&output, 65);
    assert!(
        text(&output.stdout)
            .ends_with("missing file: index.md\n1 problem: the repository is not sound\n"),
        "{}",
        text(&output.stdout)
    );
    assert_eq!(
        kinds(&integrity(&site, &["--format", "json"])),
        ["missing_file"]
    );
}

#[test]
fn missing_and_damaged_objects_are_reported() {
    let site = pulled();
    let repository = site.repository();
    let git = |args: &[&str]| site.git.run(&repository, args).unwrap();
    // Unpack the clone's packs into loose objects, so single objects can be removed or replaced.
    let packs: Vec<PathBuf> = fs::read_dir(repository.join(".git/objects/pack"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "pack"))
        .collect();
    for pack in packs {
        let moved = site.work.join("moved.pack");
        fs::rename(&pack, &moved).unwrap();
        for extension in ["idx", "rev"] {
            let _ = fs::remove_file(pack.with_extension(extension));
        }
        let status = site
            .git
            .command(&repository)
            .args(["unpack-objects", "-q"])
            .stdin(fs::File::open(&moved).unwrap())
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
    let loose = |id: &str| {
        let (directory, file) = id.split_at(2);
        repository.join(".git/objects").join(directory).join(file)
    };
    let gone = git(&["rev-parse", "main:index.md"]);
    let altered = git(&["rev-parse", "main:site.toml"]);
    let tree = git(&["rev-parse", "main^{tree}"]);
    fs::remove_file(loose(&gone)).unwrap();
    let replacement = fs::read(loose(&tree)).unwrap();
    let target = loose(&altered);
    let mut permissions = fs::metadata(&target).unwrap().permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the test replaces an object file git made read-only"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(&target, permissions).unwrap();
    fs::write(&target, replacement).unwrap();
    let output = integrity(&site, &[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "missing blob {} in the history of environment production\n",
            short(&gone)
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("damaged object {}: ", short(&altered))),
        "{stdout}"
    );
    let output = integrity(&site, &["--format", "json"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let problems = json["problems"].as_array().unwrap();
    let missing = problems
        .iter()
        .find(|p| p["kind"] == "missing_object")
        .unwrap();
    assert_eq!(missing["object"], gone.as_str());
    assert_eq!(missing["object_kind"], "blob");
    assert_eq!(missing["environment"], "production");
    let damaged = problems
        .iter()
        .find(|p| p["kind"] == "damaged_object")
        .unwrap();
    assert_eq!(damaged["object"], altered.as_str());
    assert!(damaged["reason"].is_string());
}

#[test]
fn no_repository_damaged_repository_and_invalid_settings_have_their_statuses() {
    let site = Site::new(TWO);
    let output = integrity(&site, &[]);
    assert_status(&output, 66);
    assert!(
        text(&output.stderr).contains("no repository"),
        "{}",
        text(&output.stderr)
    );
    fs::create_dir_all(site.repository().join(".git")).unwrap();
    assert_status(&integrity(&site, &[]), 65);
    fs::write(site.work.join("settings.toml"), "schema = \"one\"\n").unwrap();
    assert_status(&integrity(&site, &[]), 78);
    let output = command(&["integrity"], &[]).output().unwrap();
    assert_status(&output, 2);
}
