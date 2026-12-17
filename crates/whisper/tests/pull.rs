//! Process tests of `whisper pull` (specs/007-git-repository-access/contracts/whisper-cli.md;
//! FR-001–FR-008, FR-016, FR-016a, FR-016b, FR-017, SC-006; research R10).

#[path = "support/process.rs"]
#[expect(
    dead_code,
    reason = "these tests run whisper with their own environment, not `run`"
)]
mod process;

#[path = "support/site_repository.rs"]
mod site_repository;

use std::fs;
use std::net::TcpListener;

use process::{command, text};
use site_repository::{ONE, Site, TOKEN, TWO, assert_status, short};

#[test]
fn the_first_pull_clones_and_later_pulls_report_each_branch() {
    let site = Site::new(TWO);
    let first = site.head("main");
    let output = site.pull(&["--environment", "Not Valid"]);
    assert_status(&output, 2);
    assert!(!site.repository().exists());
    let output = site.pull(&[]);
    assert_status(&output, 0);
    let repository = site.repository();
    assert_eq!(
        text(&output.stdout),
        format!(
            "cloned {} into {}\n\
             production  main     {c}  current\n\
             staging     staging  {c}  created\n\
             working copy unchanged\n",
            site.origin.display(),
            repository.display(),
            c = short(&first),
        )
    );
    assert_eq!(fs::read(repository.join("index.md")).unwrap(), b"hello\n");
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 0);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["cloned"], false);
    assert_eq!(json["branches"][0]["environment"], "production");
    assert_eq!(json["branches"][0]["status"], "current");
    assert_eq!(json["branches"][0]["before"], first.as_str());
    assert_eq!(json["branches"][1]["status"], "current");
    assert_eq!(json["working_copy"]["status"], "unchanged");
    assert_eq!(json["working_copy"]["to"], serde_json::Value::Null);
}

#[test]
fn a_moved_branch_fast_forwards_and_a_rewritten_one_is_refused() {
    let site = Site::new(TWO);
    assert_status(&site.pull(&[]), 0);
    let before = site.head("main");
    let held = site.head("staging");
    let after = site.commit("main", &[("index.md", b"changed\n"), ("new.md", b"new\n")]);
    let _ = site.git.rewrite(&site.origin, "staging").unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "production  main     {} → {}  fast-forward, 1 verified\n",
            short(&before),
            short(&after)
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "refused: the remote's history no longer contains {}",
            short(&held)
        )),
        "{stdout}"
    );
    assert!(
        stdout.ends_with(&format!("working copy updated to main {}\n", short(&after))),
        "{stdout}"
    );
    let repository = site.repository();
    assert_eq!(fs::read(repository.join("index.md")).unwrap(), b"changed\n");
    assert_eq!(fs::read(repository.join("new.md")).unwrap(), b"new\n");
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 65);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["branches"][1]["status"], "refused");
    assert_eq!(json["branches"][1]["after"], held.as_str());
    assert_eq!(json["branches"][1]["remote"], site.head("staging").as_str());
}

#[test]
fn a_branch_missing_on_the_remote_is_reported_with_any_local_commit() {
    // A missing branch is not current, so the pull reports it and exits 65 (`is_clean`).
    let site = Site::new("production = \"main\"\nstaging = \"staging\"\npreview = \"preview\"\n");
    assert_status(&site.pull(&[]), 65);
    let staging = site.head("staging");
    site.git
        .run(&site.origin, &["branch", "-D", "staging"])
        .unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("preview     preview  —             missing on the remote\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "staging     staging  {}  missing on the remote\n",
            short(&staging)
        )),
        "{stdout}"
    );
}

#[test]
fn changed_files_in_the_working_copy_stop_its_update() {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    fs::write(site.repository().join("index.md"), "edited by hand\n").unwrap();
    let _ = site.commit("main", &[("new.md", b"new\n")]);
    let output = site.pull(&[]);
    assert_status(&output, 65);
    assert!(
        text(&output.stderr).contains("index.md"),
        "{}",
        text(&output.stderr)
    );
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 65);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        fs::read(site.repository().join("index.md")).unwrap(),
        b"edited by hand\n"
    );
}

#[test]
fn an_interrupted_update_is_finished_and_a_failing_one_is_reported() {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    let record = site
        .repository()
        .join(".git")
        .join("whisper")
        .join("checkout");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    let head = site.head("main");
    fs::write(&record, &head).unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 0);
    assert!(
        text(&output.stdout).ends_with(&format!(
            "working copy updated to main {}, finishing an interrupted update\n",
            short(&head)
        )),
        "{}",
        text(&output.stdout)
    );
    fs::write(&record, &head).unwrap();
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 0);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["working_copy"]["status"], "finished");
    assert_eq!(json["working_copy"]["from"], serde_json::Value::Null);
    assert_eq!(json["working_copy"]["to"], head.as_str());
    // A record that cannot be written stops the update with an I/O failure.
    fs::create_dir(&record).unwrap();
    fs::write(record.join("inside"), "x").unwrap();
    let _ = site.commit("main", &[("new.md", b"new\n")]);
    let output = site.pull(&[]);
    assert_status(&output, 1);
    assert_eq!(text(&output.stdout), "");
}

#[test]
fn the_json_outcome_names_the_working_copy_commits() {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    let before = site.head("main");
    let after = site.commit("main", &[("new.md", b"new\n")]);
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 0);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["branches"][0]["status"], "fast_forward");
    assert_eq!(json["working_copy"]["status"], "updated");
    assert_eq!(json["working_copy"]["from"], before.as_str());
    assert_eq!(json["working_copy"]["to"], after.as_str());
}

#[test]
fn configuration_and_destination_problems_have_their_statuses() {
    let site = Site::new(ONE);
    site.settings("git@example.com:me/site.git", "");
    let output = site.pull(&[]);
    assert_status(&output, 78);
    fs::write(site.work.join("settings.toml"), "schema = \"one\"\n").unwrap();
    assert_status(&site.pull(&[]), 78);
    fs::write(
        site.work.join("settings.toml"),
        "schema = 1\nsite_directory = \"site\"\n",
    )
    .unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 78);
    assert!(!site.repository().exists());
    site.settings(&site.origin.display().to_string(), "");
    fs::create_dir_all(site.repository()).unwrap();
    fs::write(site.repository().join("notes.txt"), "mine").unwrap();
    assert_status(&site.pull(&[]), 73);
    assert_eq!(
        fs::read(site.repository().join("notes.txt")).unwrap(),
        b"mine"
    );
    fs::remove_dir_all(site.repository()).unwrap();
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    site.settings(&format!("https://{closed}/origin"), "");
    let output = site.pull(&[]);
    assert_status(&output, 69);
    assert!(!site.repository().exists());
    let output = command(&["pull"], &[]).output().unwrap();
    assert_status(&output, 2);
}

#[test]
fn a_clone_without_a_site_configuration_stays_and_exits_78() {
    let mut site = Site::new(ONE);
    site.git
        .run(&site.origin, &["rm", "--quiet", "site.toml"])
        .unwrap();
    site.git
        .run(&site.origin, &["commit", "--quiet", "-m", "no site"])
        .unwrap();
    site.trusted = site.head("main");
    site.settings(&site.origin.display().to_string(), "");
    let output = site.pull(&[]);
    assert_status(&output, 78);
    assert!(
        text(&output.stdout).starts_with("cloned "),
        "{}",
        text(&output.stdout)
    );
    assert!(site.repository().join(".git").exists());
    assert!(site.repository().join("index.md").exists());
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 78);
    assert_eq!(text(&output.stdout), "");
}

#[test]
fn a_private_https_remote_is_cloned_with_the_stored_token() {
    let site = Site::new(TWO);
    let server = site.serve(Some(TOKEN));
    // Before the first clone, no environment is known, so one must be named.
    site.store_token("production", TOKEN);
    let output = site.pull(&[]);
    assert_status(&output, 2);
    site.assert_no_token(&output);
    let output = site.whisper(
        &["pull", "--environment", "production"],
        &[("WHISPER_LOG", "trace")],
        None,
    );
    assert_status(&output, 0);
    assert!(
        text(&output.stdout).starts_with(&format!("cloned {} into ", server.url("origin"))),
        "{}",
        text(&output.stdout)
    );
    site.assert_no_token(&output);
    assert!(server.requests().authenticated > 0);
    let _ = site.commit("main", &[("new.md", b"new\n")]);
    let output = site.whisper(
        &["pull", "--environment", "production"],
        &[("WHISPER_LOG", "trace")],
        None,
    );
    assert_status(&output, 0);
    site.assert_no_token(&output);
    // With two environments, which one's token to send must be chosen.
    let output = site.pull(&[]);
    assert_status(&output, 2);
    assert_status(&site.pull(&["--environment", "nowhere"]), 2);
    // Without the key, the token cannot be read.
    let output = site.whisper(
        &["pull", "--environment", "production"],
        &[("WHISPER_SECRETS_KEY", "")],
        None,
    );
    assert_status(&output, 69);
}

#[test]
fn the_only_environment_s_token_is_used_and_a_wrong_one_is_refused() {
    let site = Site::new(ONE);
    let _server = site.serve(Some(TOKEN));
    site.store_token("anywhere", TOKEN);
    let output = site.pull(&["--environment", "anywhere"]);
    assert_status(&output, 0);
    assert!(
        text(&output.stderr).contains(
            "warning: the site does not define environment anywhere; its git.remote.token stays \
             stored until removed"
        ),
        "{}",
        text(&output.stderr)
    );
    site.assert_no_token(&output);
    site.store_token("production", "ghp-wrong");
    let output = site.pull(&[]);
    assert_status(&output, 77);
    site.assert_no_token(&output);
    let output = site.whisper(
        &[
            "secret",
            "remove",
            "git.remote.token",
            "--environment",
            "production",
        ],
        &[],
        None,
    );
    assert_status(&output, 0);
    assert_status(&site.pull(&[]), 77);
}

#[test]
fn an_unusable_certificate_setting_is_invalid_configuration() {
    let site = Site::new(ONE);
    let server = site.serve(None);
    fs::write(site.work.join("authority.pem"), "not a certificate").unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 78);
    assert!(
        text(&output.stderr).contains("trusted certificate"),
        "{}",
        text(&output.stderr)
    );
    fs::remove_file(site.work.join("authority.pem")).unwrap();
    assert_status(&site.pull(&[]), 78);
    fs::write(site.work.join("authority.pem"), server.authority()).unwrap();
    assert_status(&site.pull(&[]), 0);
    assert_eq!(server.requests().authenticated, 0);
}

#[test]
fn an_untrusted_server_is_unreachable() {
    let site = Site::new(ONE);
    let server = site.serve(None);
    site.settings(&server.url("origin"), "");
    let output = site.pull(&[]);
    assert_status(&output, 69);
    assert!(!site.repository().exists());
}
