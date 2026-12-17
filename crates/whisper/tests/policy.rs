//! Process tests of `whisper policy validate`, and of policy in `whisper validate`
//! (specs/005-policy-engine/contracts/whisper-cli.md; FR-014 to FR-018, SC-002).

#[path = "support/process.rs"]
#[expect(
    dead_code,
    reason = "these tests run whisper through the sandbox, not `run`"
)]
mod process;
#[path = "support/site.rs"]
#[expect(dead_code, reason = "these tests use only part of the sandbox")]
mod site;

use std::fs;
use std::path::PathBuf;

use process::text;
use site::Sandbox;

/// A sandbox with a site at `work/site` made by `whisper init`, and its policy directory.
fn initialized() -> Result<(Sandbox, PathBuf), String> {
    let sandbox = Sandbox::new().map_err(|e| e.to_string())?;
    let output = sandbox.run(&["init", "site", "--admin", "ana"], &[])?;
    if output.status.code() == Some(0) {
        let policy = sandbox
            .work()
            .join("site")
            .join("repository")
            .join("policy");
        Ok((sandbox, policy))
    } else {
        Err(text(&output.stderr))
    }
}

/// The value after `prefix` on the line of `output` that starts with it.
fn line_after(output: &str, prefix: &str) -> Option<String> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .map(str::to_owned)
}

#[test]
fn a_valid_policy_reports_its_files_and_fingerprint() {
    let (sandbox, policy) = initialized().unwrap();
    let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines[..4],
        [
            format!("checked {}", policy.join("identities.toml").display()).as_str(),
            format!("checked {}", policy.join("roles.toml").display()).as_str(),
            format!("checked {}", policy.join("signers.toml").display()).as_str(),
            "policy is valid",
        ]
    );
    let fingerprint = line_after(&stdout, "policy fingerprint ").unwrap();
    assert!(fingerprint.starts_with("sha256:"));
    assert_eq!(fingerprint.len(), 71);
    assert_eq!(lines.len(), 5);
    assert_eq!(text(&output.stderr), "");

    let all = sandbox.run(&["validate"], &[]).unwrap();
    assert_eq!(
        line_after(&text(&all.stdout), "policy fingerprint "),
        Some(fingerprint.clone()),
        "both commands report the same policy fingerprint"
    );

    let site = sandbox
        .run_homeless(&["policy", "validate", "--site", "site/repository"], &[])
        .unwrap();
    assert_eq!(site.status.code(), Some(0), "{}", text(&site.stderr));
    assert_eq!(
        line_after(&text(&site.stdout), "policy fingerprint "),
        Some(fingerprint)
    );
}

#[test]
fn the_json_report_holds_the_policy_fingerprint() {
    let (sandbox, _) = initialized().unwrap();
    let output = sandbox
        .run(&["policy", "validate", "--format", "json"], &[])
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["fingerprint"], report["policy_fingerprint"]);
    assert_eq!(report["files"].as_array().unwrap().len(), 3);
}

/// The identities file `text`, its first admin given `keys`.
fn with_keys(text: &str, keys: &str) -> String {
    let roles = "roles = [\"administrator\"]\n";
    text.replacen(roles, &format!("{roles}keys = [{keys}]\n"), 1)
}

/// The identities file `text`, its first admin and a new one given the same key.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn shared_key(text: &str) -> String {
    let key = format!("\"{}\"", testkit::git::Signer::new(1).unwrap().key());
    let bo = format!("\n[admins.bo]\nname = \"Bo\"\nroles = [\"editor\"]\nkeys = [{key}]\n");
    with_keys(text, &key) + &bo
}

/// A file of the policy, a defect, how to make it, the code reported, and the help given.
type Case = (
    &'static str,
    &'static str,
    fn(&str) -> String,
    &'static str,
    Option<&'static str>,
);

/// Every defect tested.
const CASES: [Case; 12] = [
    (
        "roles.toml",
        "a misspelled action",
        |text| text.replacen("\"media.upload\"", "\"media.uplaod\"", 1),
        "error[unknown-action]",
        Some("did you mean `media.upload`?"),
    ),
    (
        "roles.toml",
        "a role including itself",
        |text| text.replacen("includes = [\"contributor\"]", "includes = [\"author\"]", 1),
        "error[role-cycle]",
        None,
    ),
    (
        "identities.toml",
        "no administrator",
        |text| text.replace("roles = [\"administrator\"]", "roles = [\"editor\"]"),
        "error[no-administrator]",
        None,
    ),
    (
        "identities.toml",
        "an extension given the administrator role",
        |text| text.replace("roles = [\"extension\"]", "roles = [\"administrator\"]"),
        "error[forbidden-grant]",
        None,
    ),
    (
        "identities.toml",
        "an unsupported schema",
        |text| text.replacen("schema = 1", "schema = 2", 1),
        "error[unsupported-schema]",
        None,
    ),
    (
        "signers.toml",
        "an unknown role in a signer rule",
        |text| text.replacen("roles = [\"administrator\"]", "roles = [\"admin\"]", 1),
        "error[unknown-role]",
        None,
    ),
    (
        "signers.toml",
        "an unknown admin in a signer rule",
        |text| text.replacen("admins = []", "admins = [\"bo\"]", 1),
        "error[invalid-value]",
        None,
    ),
    (
        "signers.toml",
        "a malformed path pattern",
        |text| text.replacen("paths = [\"*\"]", "paths = [\"/content\"]", 1),
        "error[invalid-value]",
        None,
    ),
    (
        "signers.toml",
        "a rule for nobody",
        |text| text.replacen("roles = [\"administrator\"]", "", 1),
        "error[",
        None,
    ),
    (
        "identities.toml",
        "an unsupported key",
        |text| with_keys(text, "\"ssh-rsa AAAAB3NzaC1yc2E=\""),
        "error[",
        None,
    ),
    (
        "identities.toml",
        "a key held by two admins",
        shared_key,
        "error[",
        None,
    ),
    (
        "roles.toml",
        "a path change granted to a role",
        |text| text.replacen("\"media.upload\"", "\"repository.change\"", 1),
        "error[",
        Some("grant paths in a signers file"),
    ),
];

#[test]
fn each_defect_is_reported_with_its_code_and_place() {
    for (file, defect, edit, code, help) in CASES {
        let (sandbox, policy) = initialized().unwrap();
        let path = policy.join(file);
        let before = fs::read_to_string(&path).unwrap();
        fs::write(&path, edit(&before)).unwrap();
        let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(78), "{defect}: {stderr}");
        assert!(stderr.contains(code), "{defect}: {stderr}");
        assert!(
            stderr.contains(&format!("--> {}", path.display())),
            "{defect}: {stderr}"
        );
        if let Some(help) = help {
            assert!(stderr.contains(help), "{defect}: {stderr}");
        }
        assert!(
            stderr
                .trim_end()
                .lines()
                .last()
                .unwrap()
                .starts_with("error: policy is invalid ("),
            "{defect}: {stderr}"
        );
        assert_eq!(text(&output.stdout), "");
    }
}

#[test]
fn cedar_files_are_checked_and_change_the_fingerprint() {
    let (sandbox, policy) = initialized().unwrap();
    let before = sandbox.run(&["policy", "validate"], &[]).unwrap();
    let before = line_after(&text(&before.stdout), "policy fingerprint ").unwrap();

    let rules = policy.join("rules.cedar");
    fs::write(
        &rules,
        "// Pages are never deleted.\n@id(\"no-page-deletes\")\nforbid(principal, action == Whisper::Action::\"content.delete\", resource)\nwhen { context.item.kind == \"page\" };\n",
    )
    .unwrap();
    let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!("checked {}", rules.display())),
        "{stdout}"
    );
    let after = line_after(&stdout, "policy fingerprint ").unwrap();
    assert_ne!(after, before);

    fs::write(
        &rules,
        "permit(principal, action, resource)\nwhen { 1 + };\n",
    )
    .unwrap();
    let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(stderr.contains("error[cedar-syntax]"), "{stderr}");
    assert!(
        stderr.contains(&format!("--> {}:2:", rules.display())),
        "{stderr}"
    );

    fs::write(
        &rules,
        "@id(\"ext-edit\")\npermit(principal is Whisper::Extension, action == Whisper::Action::\"content.edit\", resource);\n",
    )
    .unwrap();
    let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(stderr.contains("error[cedar-invalid]"), "{stderr}");
    assert!(stderr.contains("`ext-edit`"), "{stderr}");
}

#[test]
fn other_files_and_a_missing_directory_are_refused() {
    let (sandbox, policy) = initialized().unwrap();
    fs::write(policy.join("notes.md"), "notes").unwrap();
    let output = sandbox.run(&["policy", "validate"], &[]).unwrap();
    assert_eq!(output.status.code(), Some(78));
    assert!(text(&output.stderr).contains("error[unexpected-file]"));

    fs::remove_dir_all(&policy).unwrap();
    let output = sandbox.run(&["validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(stderr.contains("error[not-found]"), "{stderr}");
    assert!(
        stderr.contains("error: policy is invalid (1 problem in 1 file)"),
        "{stderr}"
    );
}

#[test]
fn policy_problems_wait_for_a_valid_configuration() {
    let (sandbox, policy) = initialized().unwrap();
    fs::remove_dir_all(&policy).unwrap();
    let site_toml = policy.parent().unwrap().join("site.toml");
    let site = fs::read_to_string(&site_toml).unwrap();
    fs::write(&site_toml, site.replace("title", "titel")).unwrap();
    let output = sandbox.run(&["validate"], &[]).unwrap();
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(78));
    assert!(
        stderr.contains("error: configuration is invalid"),
        "{stderr}"
    );
    assert!(!stderr.contains("policy"), "{stderr}");
    let output = sandbox.run(&["validate", "--format", "json"], &[]).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["policy_fingerprint"], serde_json::Value::Null);
}
