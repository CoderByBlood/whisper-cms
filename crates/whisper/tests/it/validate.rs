//! Process tests of `whisper validate` (contracts/whisper-cli.md; SC-002, FR-017 to FR-019).

use crate::process;
use crate::site;

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use process::text;
use site::{Sandbox, arg};

const VALID_SITE: &str = "schema = 1\n\n[site]\ntitle = \"Example\"\nbase_address = \"https://example.com/\"\n\n[environments]\nproduction = \"main\"\n";

/// A sandbox with a site at `work/site` made by `whisper init`, using the default settings.
fn initialized() -> Result<(Sandbox, PathBuf), String> {
    let sandbox = Sandbox::new().map_err(|e| e.to_string())?;
    let output = sandbox.run(&["init", "--admin", "ana", "--no-theme", "site"], &[])?;
    if output.status.code() == Some(0) {
        // One component per `join`, so the path displays as whisper prints it on every platform.
        let site_toml = sandbox
            .work()
            .join("site")
            .join("repository")
            .join("site.toml");
        Ok((sandbox, site_toml))
    } else {
        Err(text(&output.stderr))
    }
}

/// A settings file at `work/<name>` with `body` after `schema = 1`.
fn settings(sandbox: &Sandbox, name: &str, body: &str) -> Result<PathBuf, String> {
    let path = sandbox.work().join(name);
    fs::write(&path, format!("schema = 1\n{body}")).map_err(|e| e.to_string())?;
    Ok(path)
}

#[test]
fn a_valid_site_reports_the_files_checked_and_its_fingerprint() {
    let (sandbox, site_toml) = initialized().unwrap();
    let output = sandbox.run(&["validate"], &[]).unwrap();
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let settings = sandbox.default_settings().unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    let policy = site_toml.parent().unwrap().join("policy");
    assert_eq!(lines[0], format!("checked {}", settings.display()));
    assert_eq!(lines[1], format!("checked {}", site_toml.display()));
    assert_eq!(
        lines[2],
        format!("checked {}", policy.join("identities.toml").display())
    );
    assert_eq!(
        lines[3],
        format!("checked {}", policy.join("roles.toml").display())
    );
    assert_eq!(
        lines[4],
        format!("checked {}", policy.join("signers.toml").display())
    );
    assert_eq!(lines[5], "checked 0 posts and 0 pages");
    assert_eq!(lines[6], "configuration is valid");
    let fingerprint = lines[7].strip_prefix("fingerprint sha256:").unwrap();
    assert_eq!(fingerprint.len(), 64);
    assert!(fingerprint.chars().all(|c| c.is_ascii_hexdigit()));
    let policy_fingerprint = lines[8].strip_prefix("policy fingerprint sha256:").unwrap();
    assert_eq!(policy_fingerprint.len(), 64);
    assert_ne!(policy_fingerprint, fingerprint);
    assert_eq!(lines.len(), 9);
    // A new site does not name its language yet.
    let notice = format!(
        "notice[search-without-rules]: the site names no language, so a search finds words only as \
         they are written\n  --> {}\n  = help: write its code as `language` under `[site]`, such as \
         `language = \"en\"`\n",
        site_toml.display()
    );
    assert_eq!(text(&output.stderr), notice);
}

/// Each defect, the file it is written to (`None` for `site.toml`), and the code expected.
fn defects() -> Vec<(&'static str, Option<&'static str>, Vec<u8>)> {
    vec![
        ("syntax", None, b"schema = \n".to_vec()),
        ("not-utf8", None, b"schema = 1\n# \xFF\n".to_vec()),
        (
            "byte-order-mark",
            None,
            b"\xEF\xBB\xBFschema = 1\n".to_vec(),
        ),
        ("too-large", None, vec![b'#'; 4 * 1024 * 1024 + 1]),
        (
            "unsupported-schema",
            None,
            VALID_SITE.replace("schema = 1", "schema = 2").into_bytes(),
        ),
        (
            "unknown-setting",
            None,
            VALID_SITE.replace("title", "titel").into_bytes(),
        ),
        (
            "missing-setting",
            None,
            VALID_SITE.replace("title = \"Example\"\n", "").into_bytes(),
        ),
        (
            "wrong-type",
            None,
            VALID_SITE.replace("\"Example\"", "7").into_bytes(),
        ),
        (
            "invalid-value",
            None,
            VALID_SITE
                .replace("https://example.com/", "ftp://example.com/")
                .into_bytes(),
        ),
        (
            "duplicate-branch",
            None,
            format!("{VALID_SITE}staging = \"main\"\n").into_bytes(),
        ),
        (
            "credential-in-address",
            None,
            VALID_SITE
                .replace("https://", "https://ann:pw@")
                .into_bytes(),
        ),
        (
            "site-setting-in-local-settings",
            Some("title = \"x\"\n"),
            Vec::new(),
        ),
        (
            "insecure-address",
            Some("repository = \"http://example.com/site.git\"\n"),
            Vec::new(),
        ),
    ]
}

#[test]
fn each_defect_is_reported_with_its_code_and_place() {
    for (code, settings_body, site_bytes) in defects() {
        let (sandbox, site_toml) = initialized().unwrap();
        let mut args = vec!["validate".to_owned()];
        match settings_body {
            Some(body) => {
                let site_dir = sandbox.work().join("site");
                let path = settings(
                    &sandbox,
                    "instance.toml",
                    &format!("site_directory = '{}'\n{body}", site_dir.display()),
                )
                .unwrap();
                args.extend(["--settings".to_owned(), arg(&path)]);
            }
            None => fs::write(&site_toml, &site_bytes).unwrap(),
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = sandbox.run(&args, &[]).unwrap();
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(78), "{code}: {stderr}");
        assert!(
            stderr.contains(&format!("error[{code}]: ")),
            "{code}: {stderr}"
        );
        assert!(stderr.contains("  --> "), "{code}: {stderr}");
        assert!(
            stderr
                .lines()
                .last()
                .unwrap()
                .starts_with("error: configuration is invalid ("),
            "{stderr}"
        );
        assert_eq!(text(&output.stdout), "", "{code}");
        assert!(!stderr.contains("ann:pw"), "values are never shown");
    }
}

#[test]
fn positions_expectations_and_help_are_shown() {
    let (sandbox, site_toml) = initialized().unwrap();
    fs::write(&site_toml, VALID_SITE.replace("title", "titel")).unwrap();
    let stderr = text(&sandbox.run(&["validate"], &[]).unwrap().stderr);
    assert!(
        stderr.contains(&format!(
            "error[unknown-setting]: unknown setting `site.titel`\n  --> {}:4:1\n  = expected: one of `title`, `description`, `base_address`, `time_zone`, `language`, `default_category`, `theme`, `icon`, `plugin_order`\n  = help: did you mean `site.title`?\n",
            site_toml.display()
        )),
        "{stderr}"
    );
}

#[test]
fn missing_and_unreadable_files_are_reported() {
    let (sandbox, site_toml) = initialized().unwrap();
    fs::remove_file(&site_toml).unwrap();
    let output = sandbox.run(&["validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(
        stderr.contains(&format!(
            "error[not-found]: the file does not exist\n  --> {}\n",
            site_toml.display()
        )),
        "{stderr}"
    );
    assert!(stderr.contains("= help: "), "{stderr}");

    fs::create_dir(&site_toml).unwrap();
    let stderr = text(&sandbox.run(&["validate"], &[]).unwrap().stderr);
    assert!(stderr.contains("error[unreadable]"), "{stderr}");
}

#[test]
fn a_linked_site_configuration_is_refused() {
    let (sandbox, site_toml) = initialized().unwrap();
    let target = sandbox.work().join("elsewhere.toml");
    fs::rename(&site_toml, &target).unwrap();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&target, &site_toml);
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&target, &site_toml);
    if linked.is_ok() {
        let stderr = text(&sandbox.run(&["validate"], &[]).unwrap().stderr);
        assert!(stderr.contains("error[is-link]"), "{stderr}");
    }
}

#[test]
fn more_than_fifty_problems_are_cut_short() {
    let (sandbox, site_toml) = initialized().unwrap();
    let extra = (0..60).fold(String::new(), |mut text, n| {
        let _ = writeln!(text, "unknown{n} = 1");
        text
    });
    fs::write(&site_toml, format!("{extra}{VALID_SITE}")).unwrap();
    let stderr = text(&sandbox.run(&["validate"], &[]).unwrap().stderr);
    assert_eq!(
        stderr.matches("error[unknown-setting]").count(),
        50,
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!(
            "… and 10 more problems in {}\n",
            site_toml.display()
        )),
        "{stderr}"
    );
    assert!(stderr.ends_with("error: configuration is invalid (60 problems in 1 file)\n"));
}

#[test]
fn the_json_report_has_the_documented_shape() {
    let (sandbox, site_toml) = initialized().unwrap();
    let output = sandbox.run(&["validate", "--format", "json"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["format"], 1);
    assert_eq!(report["valid"], true);
    assert!(
        report["fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    assert_eq!(report["files"].as_array().unwrap().len(), 5);
    assert_eq!(report["files"][1]["problems"], serde_json::json!([]));
    assert!(
        report["policy_fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );

    fs::write(&site_toml, VALID_SITE.replace("title", "titel")).unwrap();
    let output = sandbox.run(&["validate", "--format", "json"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(78));
    assert_eq!(text(&output.stderr), "");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], false);
    assert_eq!(report["fingerprint"], serde_json::Value::Null);
    assert_eq!(report["policy_fingerprint"], serde_json::Value::Null);
    let file = &report["files"][0];
    assert_eq!(file["path"], site_toml.display().to_string());
    assert_eq!(file["omitted"], 0);
    let unknown = file["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "unknown-setting")
        .unwrap();
    assert_eq!(unknown["setting"], "site.titel");
    assert_eq!(unknown["line"], 4);
    assert_eq!(unknown["column"], 1);
    assert_eq!(unknown["help"], "did you mean `site.title`?");
    let missing = file["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "missing-setting")
        .unwrap();
    assert_eq!(missing["help"], serde_json::Value::Null);
}

#[test]
fn site_checks_only_the_repository_and_refuses_instance_options() {
    let (sandbox, _) = initialized().unwrap();
    let repository = sandbox.work().join("site/repository");
    let output = sandbox
        .run_homeless(&["validate", "--site", "site/repository"], &[])
        .unwrap();
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(stdout.starts_with(&format!(
        "checked {}\nchecked {}\nchecked {}\nchecked {}\nchecked 0 posts and 0 pages\nconfiguration is valid\n",
        repository.join("site.toml").display(),
        repository.join("policy").join("identities.toml").display(),
        repository.join("policy").join("roles.toml").display(),
        repository.join("policy").join("signers.toml").display(),
    )));

    for option in ["--settings", "--site-dir", "--repository"] {
        let output = sandbox
            .run(&["validate", "--site", "site/repository", option, "x"], &[])
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{option}");
    }
    let output = sandbox
        .run_homeless(&["validate", "--site", "absent"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(78));
}

#[test]
fn options_and_variables_override_the_settings_file() {
    let (sandbox, _) = initialized().unwrap();
    let site_dir = arg(&sandbox.work().join("site"));
    // No settings file at all: the site directory from a variable is enough.
    let output = sandbox
        .run_homeless(
            &["validate", "--settings", "absent.toml"],
            &[("WHISPER_SITE_DIR", &site_dir)],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(78), "a named file must exist");

    let fresh = Sandbox::new().unwrap();
    fs::create_dir_all(fresh.work().join("site/repository")).unwrap();
    fs::write(fresh.work().join("site/repository/site.toml"), VALID_SITE).unwrap();
    starter_policy(&fresh.work().join("site/repository")).unwrap();
    let output = fresh
        .run(
            &["validate"],
            &[("WHISPER_SITE_DIR", "site"), ("WHISPER_SETTINGS", "")],
        )
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("checked "));

    let output = fresh
        .run(
            &[
                "validate",
                "--site-dir",
                "site",
                "--repository",
                "git://example.com/r.git",
            ],
            &[],
        )
        .unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(stderr.contains("error[insecure-address]"), "{stderr}");
    assert!(
        stderr.contains("--> <command line or environment>\n"),
        "{stderr}"
    );

    let output = fresh
        .run(
            &["validate"],
            &[
                ("WHISPER_SITE_DIR", "site"),
                ("WHISPER_REPOSITORY", "https://u:p@example.com/r.git"),
            ],
        )
        .unwrap();
    assert!(text(&output.stderr).contains("error[credential-in-address]"));

    let settings = settings(&fresh, "custom.toml", "site_directory = 'site'\n").unwrap();
    let output = fresh
        .run(&["validate"], &[("WHISPER_SETTINGS", &arg(&settings))])
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn without_a_home_the_default_location_is_a_usage_error() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox.run_homeless(&["validate"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("--settings"));
}

#[test]
fn the_help_lists_the_instance_options() {
    let sandbox = Sandbox::new().unwrap();
    let stdout = text(&sandbox.run(&["validate", "--help"], &[]).unwrap().stdout);
    for option in [
        "--settings",
        "--site-dir",
        "--repository",
        "--site",
        "--format",
    ] {
        assert!(stdout.contains(option), "{option}");
    }
}

// Precedence (FR-011 to FR-016, SC-006).

/// Writes the starter policy of `admin:ana` into `repository`, as `whisper init` does.
fn starter_policy(repository: &std::path::Path) -> Result<(), String> {
    let identities = application::policy::Identities::starter(
        domain::policy::IdentityName::new("ana").map_err(|e| e.to_string())?,
        domain::policy::DisplayName::new("Ana").map_err(|e| e.to_string())?,
        Vec::new(),
    );
    let policy = repository.join("policy");
    fs::create_dir_all(&policy).map_err(|e| e.to_string())?;
    fs::write(
        policy.join("roles.toml"),
        adapter_config::render_roles(&application::policy::default_roles()),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        policy.join("identities.toml"),
        adapter_config::render_identities(&identities),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        policy.join("signers.toml"),
        adapter_config::render_signers(&application::policy::default_signers()),
    )
    .map_err(|e| e.to_string())
}

/// A repository at `work/<name>/repository` holding `site_toml` and the starter policy.
fn repository(sandbox: &Sandbox, name: &str, site_toml: &str) -> Result<PathBuf, String> {
    let directory = sandbox.work().join(name);
    fs::create_dir_all(directory.join("repository")).map_err(|e| e.to_string())?;
    fs::write(directory.join("repository/site.toml"), site_toml).map_err(|e| e.to_string())?;
    starter_policy(&directory.join("repository"))?;
    Ok(directory)
}

/// The fingerprint `validate` prints, or the whole output when there is none.
fn fingerprint(output: &std::process::Output) -> String {
    let stdout = text(&output.stdout);
    stdout
        .lines()
        .find_map(|line| line.strip_prefix("fingerprint "))
        .map_or_else(
            || format!("{stdout}{}", text(&output.stderr)),
            str::to_owned,
        )
}

#[test]
fn an_option_beats_a_variable_beats_the_file() {
    let sandbox = Sandbox::new().unwrap();
    for name in ["from-file", "from-variable", "from-option"] {
        repository(&sandbox, name, &VALID_SITE.replace("Example", name)).unwrap();
    }
    let alone = |name: &str| {
        fingerprint(
            &sandbox
                .run_homeless(&["validate", "--site", &format!("{name}/repository")], &[])
                .unwrap(),
        )
    };
    let settings = settings(&sandbox, "instance.toml", "site_directory = 'from-file'\n").unwrap();
    let settings = arg(&settings);
    let variable = [("WHISPER_SITE_DIR", "from-variable")];

    let file = sandbox
        .run(&["validate", "--settings", &settings], &[])
        .unwrap();
    assert_eq!(fingerprint(&file), alone("from-file"));
    let empty = sandbox
        .run(
            &["validate", "--settings", &settings],
            &[("WHISPER_SITE_DIR", "")],
        )
        .unwrap();
    assert_eq!(
        fingerprint(&empty),
        alone("from-file"),
        "an empty variable is unset"
    );
    let from_variable = sandbox
        .run(&["validate", "--settings", &settings], &variable)
        .unwrap();
    assert_eq!(fingerprint(&from_variable), alone("from-variable"));
    let from_option = sandbox
        .run(
            &[
                "validate",
                "--settings",
                &settings,
                "--site-dir",
                "from-option",
            ],
            &variable,
        )
        .unwrap();
    assert_eq!(fingerprint(&from_option), alone("from-option"));
    assert_ne!(alone("from-file"), alone("from-option"));
}

#[test]
fn relative_paths_in_the_file_give_the_same_result_from_any_directory() {
    let sandbox = Sandbox::new().unwrap();
    repository(&sandbox, "site", VALID_SITE).unwrap();
    let settings = arg(&settings(&sandbox, "instance.toml", "site_directory = 'site'\n").unwrap());
    let from_work = sandbox
        .run(&["validate", "--settings", &settings], &[])
        .unwrap();
    assert_eq!(
        from_work.status.code(),
        Some(0),
        "{}",
        text(&from_work.stderr)
    );
    let from_elsewhere = process::command(&["validate", "--settings", &settings], &[])
        .current_dir(sandbox.home())
        .output()
        .unwrap();
    assert_eq!(text(&from_elsewhere.stdout), text(&from_work.stdout));
}

#[test]
fn with_no_settings_anywhere_the_default_location_is_named_with_a_way_forward() {
    let sandbox = Sandbox::new().unwrap();
    let output = sandbox.run(&["validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(
        stderr.contains(&format!(
            "--> {}\n",
            sandbox.default_settings().unwrap().display()
        )),
        "{stderr}"
    );
    for words in [
        "default location",
        "whisper init",
        "--settings",
        "--site-dir",
    ] {
        assert!(stderr.contains(words), "{words}: {stderr}");
    }
}

#[test]
fn the_printed_fingerprint_is_the_golden_one() {
    // The configuration of domain's golden test, in a file (data-model.md, SC-004).
    let sandbox = Sandbox::new().unwrap();
    repository(
        &sandbox,
        "golden",
        "schema = 1\n\n[site]\ntitle = \"Example\"\ndescription = \"Notes on examples\"\nbase_address = \"https://example.com/\"\ntime_zone = \"Europe/London\"\n\n[environments]\nproduction = \"main\"\nstaging = \"staging\"\n",
    )
    .unwrap();
    let output = sandbox
        .run_homeless(&["validate", "--site", "golden/repository"], &[])
        .unwrap();
    assert_eq!(
        fingerprint(&output),
        "sha256:07c24820f224e5690e79104f76893c8e7f5a2d40b1a63eb6af9076fcafefd550"
    );
}

// Instances (SC-005).

#[test]
fn two_instances_of_one_site_report_the_same_fingerprint() {
    let sandbox = Sandbox::new().unwrap();
    repository(&sandbox, "one", VALID_SITE).unwrap();
    repository(&sandbox, "two", VALID_SITE).unwrap();
    let a = settings(&sandbox, "a.toml", "site_directory = 'one'\n").unwrap();
    let b = settings(
        &sandbox,
        "b.toml",
        "site_directory = 'two'\nrepository = 'https://example.com/site.git'\n",
    )
    .unwrap();
    let a = sandbox
        .run(&["validate", "--settings", &arg(&a)], &[])
        .unwrap();
    let b = sandbox
        .run(&["validate", "--settings", &arg(&b)], &[])
        .unwrap();
    assert_eq!(a.status.code(), Some(0), "{}", text(&a.stderr));
    assert_eq!(fingerprint(&a), fingerprint(&b));
}

/// A credential, planted in settings to check it is never shown.
const SECRET: &str = "s3cr3t-pa55";

#[test]
fn a_planted_credential_never_appears_in_any_output() {
    let credential = format!("https://ann:{SECRET}@example.com/r.git");
    let sandbox = Sandbox::new().unwrap();
    repository(
        &sandbox,
        "site",
        &format!(
            "schema = 1\n[site]\ntitle = '{credential}'\ndescription = '{credential}'\nbase_address = '{credential}'\ntime_zone = '{credential}'\n[environments]\nproduction = '{credential}'\n"
        ),
    )
    .unwrap();
    let file = settings(
        &sandbox,
        "instance.toml",
        &format!("site_directory = 'site'\nrepository = '{credential}'\ntitle = '{credential}'\n"),
    )
    .unwrap();
    let file = arg(&file);
    let runs = [
        vec!["validate", "--settings", &file],
        vec!["validate", "--settings", &file, "--format", "json"],
        vec!["validate", "--site", "site/repository"],
        vec!["validate", "--site", "site/repository", "--format", "json"],
        vec![
            "validate",
            "--site-dir",
            "site",
            "--repository",
            &credential,
        ],
        vec!["init", "--admin", "ana", "a", "--repository", &credential],
        vec!["init", "--admin", "ana", "b", "--base-address", &credential],
        vec![
            "init",
            "--admin",
            "ana",
            "c",
            "--title",
            &credential,
            "--settings",
            "c.toml",
        ],
    ];
    for args in runs {
        for env in [vec![], vec![("WHISPER_REPOSITORY", credential.as_str())]] {
            let output = sandbox.run(&args, &env).unwrap();
            let all = format!("{}{}", text(&output.stdout), text(&output.stderr));
            assert!(!all.contains(SECRET), "{args:?}: {all}");
        }
    }
}
