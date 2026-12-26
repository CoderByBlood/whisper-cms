//! Process tests of `whisper init` (contracts/whisper-cli.md; SC-001, FR-020 to FR-024).

use crate::process;
use crate::site;

use std::fs;
use std::path::{Path, PathBuf};

use process::text;
use site::{Sandbox, arg};

/// Every path under `root`, sorted, relative to it.
fn tree(root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
            let path = entry.path();
            paths.push(
                path.strip_prefix(root)
                    .map_or_default(|p| p.display().to_string()),
            );
            if path.is_dir() {
                pending.push(path);
            }
        }
    }
    paths.sort();
    paths
}

/// The branch `HEAD` names, read from the repository's files.
fn head(repository: &Path) -> String {
    fs::read_to_string(repository.join(".git/HEAD")).unwrap_or_default()
}

#[test]
fn init_creates_a_valid_site_and_says_what_to_do_next() {
    creates_a_valid_site(&[]);
}

#[test]
fn a_site_without_the_theme_is_what_it_was_before_there_was_one() {
    creates_a_valid_site(&["--no-theme"]);
}

/// `whisper init` with `more` creates a site that is valid.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn creates_a_valid_site(more: &[&str]) {
    let sandbox = Sandbox::new().unwrap();
    let args = [&["init", "--admin", "ana", "blog"], more].concat();
    let output = sandbox.run(&args, &[]).unwrap();
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let site = sandbox.work().join("blog");
    let repository = site.join("repository");
    let settings = sandbox.default_settings().unwrap();
    let policy = repository.join("policy");
    let created = format!(
        "created site directory {site}\ncreated repository {repo} (branch main, no commits)\ncreated site configuration {toml}\ncreated policy {policy} (administrator admin:ana)\ncreated settings {settings}\n",
        site = site.display(),
        repo = repository.display(),
        toml = repository.join("site.toml").display(),
        policy = policy.display(),
        settings = settings.display(),
    );
    let theme_folder: PathBuf = ["extensions", "whispercms", "default"].iter().collect();
    let theme_folder = repository.join(theme_folder);
    let theme = format!(
        "added the theme whispercms/default 0.1.2\n  {package}\n      its files, as their publisher signed them\n  {publisher}\n      trusts whispercms: the site accepts what is signed with this key\n  {grants}\n      lets the theme look published content up, and write to the log\n  {toml}\n      names the theme that shows the site\nmenu locations\n  footer   At the end of every page\n  primary  In the header of every page\nregions for widgets\n  sidebar  Beside the content, and after it on a narrow screen\nTo take it back, delete the line `theme` in site.toml, and these files.\n",
        package = theme_folder.display(),
        publisher = policy.join("whispercms-publisher.toml").display(),
        grants = policy.join("whispercms-grants.toml").display(),
        toml = repository.join("site.toml").display(),
    );
    let next = |extensions: &str| {
        format!(
            "\nnext steps:\n  1. review {toml} and {policy}\n  2. make the first signed commit:\n       git -C {repo} add site.toml policy{extensions}\n       git -C {repo} commit -S -m \"Create site\"\n  3. whisper validate\n",
            repo = repository.display(),
            toml = repository.join("site.toml").display(),
            policy = policy.display(),
        )
    };
    let (with, without) = (next(" extensions"), next(""));
    let expected = if more.is_empty() {
        [created, theme, with].concat()
    } else {
        [created, without].concat()
    };
    assert_eq!(stdout, expected);
    let themed = more.is_empty();
    assert_eq!(repository.join("extensions").exists(), themed);
    assert_eq!(policy.join("whispercms-grants.toml").exists(), themed);
    assert_eq!(head(&repository), "ref: refs/heads/main\n");
    assert!(
        !repository.join(".git/refs/heads/main").exists(),
        "no commits"
    );
    let site_toml = fs::read_to_string(repository.join("site.toml")).unwrap();
    assert!(site_toml.contains("title = \"blog\""), "{site_toml}");
    assert!(site_toml.contains("base_address = \"http://localhost:8080/\""));
    assert!(site_toml.contains("time_zone = \"UTC\""));
    assert!(site_toml.contains("production = \"main\""));
    assert_eq!(site_toml.contains("theme = \"whispercms/default\""), themed);

    let roles = fs::read_to_string(repository.join("policy/roles.toml")).unwrap();
    assert!(roles.contains("[roles.administrator]"), "{roles}");
    let identities = fs::read_to_string(repository.join("policy/identities.toml")).unwrap();
    assert!(
        identities.contains("[admins.ana]\nname = \"ana\"\nroles = [\"administrator\"]"),
        "{identities}"
    );

    let output = sandbox.run(&["validate"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn the_administrator_is_required_and_checked() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox.run(&["init", "blog"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output.stderr).contains("--admin"),
        "{}",
        text(&output.stderr)
    );
    assert!(!sandbox.work().join("blog").exists());
    for args in [
        vec!["init", "blog", "--admin", "Ana Lima"],
        vec!["init", "blog", "--admin", "ana", "--admin-name", ""],
    ] {
        let output = sandbox.run(&args, &[]).unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(!sandbox.work().join("blog").exists(), "{args:?}");
    }
    let output = sandbox
        .run(
            &[
                "init",
                "blog",
                "--admin",
                "ana.lima",
                "--admin-name",
                "Ana \"A\" Lima",
            ],
            &[],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("(administrator admin:ana.lima)"));
    let identities = fs::read_to_string(
        sandbox
            .work()
            .join("blog/repository/policy/identities.toml"),
    )
    .unwrap();
    assert!(
        identities.contains("[admins.\"ana.lima\"]\nname = 'Ana \"A\" Lima'"),
        "{identities}"
    );
}

#[test]
fn an_existing_empty_directory_is_used() {
    let sandbox = Sandbox::new().unwrap();
    fs::create_dir(sandbox.work().join("blog")).unwrap();
    let output = sandbox
        .run(&["init", "--admin", "ana", "blog"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("using empty site directory "));
}

#[test]
fn a_named_settings_file_is_used_and_named_in_the_next_steps() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox
        .run(
            &["init", "--admin", "ana", "a", "--settings", "conf/a.toml"],
            &[],
        )
        .unwrap();
    let file = sandbox.work().join("conf/a.toml");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(file.is_file());
    assert!(text(&output.stdout).ends_with(&format!(
        "3. whisper validate --settings {}\n",
        file.display()
    )));
    assert!(!sandbox.default_settings().unwrap().exists());

    let output = sandbox
        .run(
            &["init", "--admin", "ana", "b"],
            &[("WHISPER_SETTINGS", "b.toml")],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(sandbox.work().join("b.toml").is_file());
}

#[test]
fn options_set_the_starter_values() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox
        .run(
            &[
                "init",
                "--admin",
                "ana",
                "blog",
                "--title",
                "Ann's notes",
                "--base-address",
                "https://notes.example",
                "--time-zone",
                "Europe/London",
                "--repository",
                "git@example.com:ann/notes.git",
            ],
            &[],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let site_toml = fs::read_to_string(sandbox.work().join("blog/repository/site.toml")).unwrap();
    assert!(site_toml.contains("title = \"Ann's notes\""), "{site_toml}");
    assert!(site_toml.contains("base_address = \"https://notes.example/\""));
    assert!(site_toml.contains("time_zone = \"Europe/London\""));
    let settings = fs::read_to_string(sandbox.default_settings().unwrap()).unwrap();
    assert!(
        settings.contains("repository = \"git@example.com:ann/notes.git\""),
        "{settings}"
    );
}

#[test]
fn invalid_option_values_are_usage_errors_that_create_nothing() {
    for (option, value) in [
        ("--title", " padded "),
        ("--base-address", "ftp://example.com/"),
        ("--time-zone", "Europe/Lodon"),
        ("--repository", "http://example.com/r.git"),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let output = sandbox
            .run(&["init", "--admin", "ana", "blog", option, value], &[])
            .unwrap();
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{option}: {stderr}");
        assert!(
            stderr.starts_with(&format!(
                "error: the value of {option} was refused\ncaused by: "
            )),
            "{stderr}"
        );
        assert!(tree(&sandbox.work()).is_empty(), "{option}");
        assert!(tree(&sandbox.home()).is_empty(), "{option}");
    }
}

#[test]
fn the_branch_is_main_whatever_the_git_configuration_says() {
    let sandbox = Sandbox::new().unwrap();
    fs::write(
        sandbox.home().join(".gitconfig"),
        "[init]\n\tdefaultBranch = trunk\n",
    )
    .unwrap();
    let output = sandbox
        .run(&["init", "--admin", "ana", "blog"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(
        head(&sandbox.work().join("blog/repository")),
        "ref: refs/heads/main\n"
    );
}

#[test]
fn a_non_empty_directory_or_existing_settings_is_refused_and_nothing_changes() {
    let sandbox = Sandbox::new().unwrap();
    fs::create_dir(sandbox.work().join("blog")).unwrap();
    fs::write(sandbox.work().join("blog/notes.txt"), "keep").unwrap();
    let before = tree(&sandbox.work());
    let output = sandbox
        .run(&["init", "--admin", "ana", "blog"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(73));
    assert!(text(&output.stderr).contains("not empty"));
    assert_eq!(tree(&sandbox.work()), before);

    fs::write(sandbox.work().join("taken.toml"), "x").unwrap();
    let before = tree(&sandbox.work());
    let output = sandbox
        .run(
            &[
                "init",
                "--admin",
                "ana",
                "other",
                "--settings",
                "taken.toml",
            ],
            &[],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(73));
    assert!(text(&output.stderr).contains("already exists"));
    assert_eq!(tree(&sandbox.work()), before);
}

#[test]
fn a_directory_whose_parent_is_missing_is_refused() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox
        .run(&["init", "--admin", "ana", "missing/blog"], &[])
        .unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(73), "{stderr}");
    assert!(
        stderr.starts_with("error: the site could not be created\ncaused by: "),
        "{stderr}"
    );
    assert_eq!(tree(&sandbox.work()), [] as [std::string::String; 0]);
    assert_eq!(tree(&sandbox.home()), [] as [std::string::String; 0]);
}

#[test]
fn a_settings_failure_removes_the_new_site() {
    let sandbox = Sandbox::new().unwrap();
    let locked = sandbox.work().join("locked");
    fs::create_dir(&locked).unwrap();
    let original = fs::metadata(&locked).unwrap().permissions();
    let mut permissions = original.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions).unwrap();
    // Some systems (Windows directories, or running as root) ignore the read-only flag.
    if fs::write(locked.join("probe"), "x").is_err() {
        let output = sandbox
            .run(
                &[
                    "init",
                    "--admin",
                    "ana",
                    "blog",
                    "--settings",
                    &arg(&locked.join("s.toml")),
                ],
                &[],
            )
            .unwrap();
        assert_eq!(output.status.code(), Some(73), "{}", text(&output.stderr));
        assert!(!sandbox.work().join("blog").exists());
    }
    fs::set_permissions(&locked, original).unwrap();
}

#[test]
fn without_a_home_the_default_location_is_a_usage_error() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox
        .run_homeless(&["init", "--admin", "ana", "blog"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!sandbox.work().join("blog").exists());
}

#[test]
fn the_administrator_s_signing_key_is_put_in_the_policy() {
    let sandbox = Sandbox::new().unwrap();
    let run = |directory: &str, file: &str| {
        let settings = format!("{directory}.toml");
        sandbox
            .run(
                &[
                    "init",
                    directory,
                    "--admin",
                    "ana",
                    "--signing-key",
                    file,
                    "--settings",
                    &settings,
                ],
                &[],
            )
            .unwrap()
    };
    let key = testkit::git::Signer::new(1).unwrap().key().to_string();
    let line = format!("{key} ana@laptop\n");
    fs::write(sandbox.work().join("ana.pub"), line).unwrap();
    let output = run("blog", "ana.pub");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let policy = sandbox.work().join("blog/repository/policy");
    let identities = fs::read_to_string(policy.join("identities.toml")).unwrap();
    assert!(
        identities.contains(&format!("\nkeys = [\n  \"{key}\",\n]\n")),
        "{identities}"
    );
    let signers = fs::read_to_string(policy.join("signers.toml")).unwrap();
    assert!(
        signers.contains("paths = [\"*\"]\nroles = [\"administrator\"]\n"),
        "{signers}"
    );
    let output = sandbox
        .run(&["validate", "--settings", "blog.toml"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    for (file, content, status) in [
        ("missing.pub", None, 66),
        ("rsa.pub", Some("ssh-rsa AAAAB3NzaC1yc2E= ana"), 65),
        ("private", Some("-----BEGIN OPENSSH PRIVATE KEY-----"), 65),
    ] {
        if let Some(content) = content {
            fs::write(sandbox.work().join(file), content).unwrap();
        }
        let before = tree(&sandbox.work());
        let output = run("other", file);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(status), "{file}: {stderr}");
        assert!(stderr.contains(file), "{stderr}");
        assert!(!stderr.contains("PRIVATE KEY"), "{stderr}");
        assert_eq!(tree(&sandbox.work()), before, "{file}");
    }
    // Without a key, the file says how to add one.
    let output = sandbox
        .run(&["init", "--admin", "ana", "plain"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let identities = fs::read_to_string(
        sandbox
            .work()
            .join("plain/repository/policy/identities.toml"),
    )
    .unwrap();
    assert!(identities.contains("# keys = ["), "{identities}");
}
