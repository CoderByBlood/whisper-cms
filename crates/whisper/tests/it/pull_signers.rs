//! Process tests of commit verification in `whisper pull` and `whisper integrity`
//! (specs/008-commit-signer-verification/contracts/whisper-cli.md; FR-009 to FR-020, SC-001,
//! SC-003 to SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::process;
use crate::site_repository;

use std::fs;
use std::process::Output;

use process::text;
use serde_json::Value;
use site_repository::{
    IDENTITIES, ONE, PEOPLE, Site, TWO, assert_status, identities, short, signer,
};

/// The JSON document `output` holds.
fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The fingerprint of the key of `name`.
fn fingerprint(name: &str) -> String {
    signer(name).key().fingerprint().to_string()
}

/// A commit on the origin's `main` that is not signed.
fn unsigned(site: &Site, files: &[(&str, &[u8])]) -> String {
    let commit = site.git.commit(&site.origin, "main", files, "unsigned");
    commit.unwrap().as_str().to_owned()
}

/// Gives the last commit of the origin's `main` `signature`.
fn with_signature(site: &Site, signature: &str) -> String {
    let commit = site.git.with_signature(&site.origin, "main", signature);
    commit.unwrap().as_str().to_owned()
}

/// Runs `git args` in the origin.
fn git(site: &Site, args: &[&str]) -> String {
    site.git.run(&site.origin, args).unwrap()
}

/// What one refused commit's report must hold.
struct Expected {
    text: String,
    signer: Option<&'static str>,
    key: Option<&'static str>,
    reason: &'static str,
    path: Option<&'static str>,
    rule: Option<&'static str>,
}

/// A commit nobody could be told to have signed, refused for `reason`.
fn anonymous(reason: &'static str, text: &str) -> Expected {
    Expected {
        text: text.to_owned(),
        signer: None,
        key: None,
        reason,
        path: None,
        rule: None,
    }
}

/// Pulls `site`, whose `main` must stop before `refused` at the trusted commit, and checks how
/// both formats report it. Returns standard error.
fn assert_refused(site: &Site, refused: &str, expected: &Expected) -> String {
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let line = format!("refused {}: {}\n", short(refused), expected.text);
    let stdout = text(&output.stdout);
    assert!(stdout.contains(&line), "{line}\nin:\n{stdout}");
    let stderr = text(&output.stderr);
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 65);
    let json = json(&output);
    let field = |name: &str| json.pointer(&format!("/branches/0/{name}")).unwrap();
    assert_eq!(field("status"), "current");
    assert_eq!(field("after"), site.trusted.as_str());
    assert_eq!(field("verified"), 0);
    assert_eq!(
        field("refusal"),
        &serde_json::json!({
            "commit": refused,
            "signer": expected.signer,
            "key": expected.key.map(fingerprint),
            "reason": expected.reason,
            "path": expected.path,
            "rule": expected.rule,
        })
    );
    let head = site.git.head(&site.repository(), "HEAD").unwrap();
    assert_eq!(head.as_str(), site.trusted);
    stderr
}

#[test]
fn signed_commits_are_verified_and_counted() {
    let site = Site::new(TWO);
    let first = site.trusted.clone();
    let _ = site.commit("main", &[("index.md", b"2\n")]);
    let tip = site.commit_by("bo", "main", &[("content/a.md", b"a\n")]);
    let output = site.pull(&[]);
    assert_status(&output, 0);
    let stdout = text(&output.stdout);
    assert!(
        stdout.ends_with(&format!(
            "production  main     {} → {}  fast-forward, 2 verified\n\
             staging     staging  {}                 created\n\
             working copy updated to main {}\n",
            short(&first),
            short(&tip),
            short(&first),
            short(&tip),
        )),
        "{stdout}"
    );
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 0);
    let json = json(&output);
    assert_eq!(json["branches"][0]["verified"], 0);
    assert_eq!(json["branches"][0]["refusal"], Value::Null);
}

#[test]
fn signatures_that_prove_no_admin_are_refused() {
    let site = Site::new(ONE);
    let files: &[(&str, &[u8])] = &[("index.md", b"x\n")];
    assert_refused(
        &site,
        &unsigned(&site, files),
        &anonymous("unsigned", "it is not signed"),
    );
    let undo = || git(&site, &["reset", "--quiet", "--hard", &site.trusted]);
    let _ = undo();
    let _ = unsigned(&site, files);
    let pgp = "-----BEGIN PGP SIGNATURE-----\n\niQ==\n-----END PGP SIGNATURE-----";
    assert_refused(
        &site,
        &with_signature(&site, pgp),
        &anonymous(
            "unsupported_signature",
            "its signature is not an SSH signature by a supported key type",
        ),
    );
    let _ = undo();
    let _ = unsigned(&site, files);
    let other = signer("ana").sign("git", b"another commit").unwrap();
    assert_refused(
        &site,
        &with_signature(&site, &other),
        &anonymous(
            "bad_signature",
            "its signature is not valid for its content",
        ),
    );
    let _ = undo();
    let key = fingerprint("stranger");
    assert_refused(
        &site,
        &site.commit_by("stranger", "main", files),
        &Expected {
            key: Some("stranger"),
            ..anonymous(
                "unknown_signer",
                &format!("key {key} belongs to no admin in the policy"),
            )
        },
    );
    let _ = undo();
    let key = fingerprint("old");
    assert_refused(
        &site,
        &site.commit_by("old", "main", files),
        &Expected {
            signer: Some("admin:old"),
            key: Some("old"),
            ..anonymous(
                "disabled_signer",
                &format!("admin:old is disabled (key {key})"),
            )
        },
    );
}

#[test]
fn changes_the_signer_may_not_make_are_refused() {
    let site = Site::new(ONE);
    let key = fingerprint("bo");
    let refused = site.commit_by("bo", "main", &[("site.toml", b"x"), ("content/a.md", b"a")]);
    let stderr = assert_refused(
        &site,
        &refused,
        &Expected {
            signer: Some("admin:bo"),
            key: Some("bo"),
            path: Some("site.toml"),
            ..anonymous(
                "not_authorized",
                &format!("admin:bo may not change site.toml (key {key})"),
            )
        },
    );
    assert!(stderr.contains("commit refused"), "{stderr}");
    assert!(!stderr.contains("The person"), "{stderr}");
}

#[test]
fn a_cedar_rule_that_forbids_a_change_is_named() {
    let mut site = Site::new(ONE);
    let forbid: &[u8] = b"@id(\"freeze\")\nforbid (principal, action == \
        Whisper::Action::\"repository.change\", resource)\nwhen { context.path like \
        \"frozen/*\" };\n";
    site.trusted = site.commit("main", &[("policy/freeze.cedar", forbid)]);
    site.settings(&site.origin.display().to_string(), "");
    let key = fingerprint("ana");
    let refused = site.commit("main", &[("frozen/a.md", b"a")]);
    assert_refused(
        &site,
        &refused,
        &Expected {
            signer: Some("admin:ana"),
            key: Some("ana"),
            path: Some("frozen/a.md"),
            rule: Some("freeze"),
            ..anonymous(
                "not_authorized",
                &format!(
                    "admin:ana may not change frozen/a.md (key {key}) by \
                     freeze"
                ),
            )
        },
    );
}

#[test]
fn a_path_that_cannot_be_part_of_a_site_is_refused_and_shown_safely() {
    let site = Site::new(ONE);
    let blob = git(&site, &["rev-parse", "main:index.md"]);
    let id = (0..blob.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(blob.get(at..at + 2).unwrap(), 16).unwrap());
    let mut tree = b"100644 evil\x1b[2J.md\0".to_vec();
    tree.extend(id);
    let tree = site.git.store(&site.origin, "tree", &tree).unwrap();
    let commit = git(&site, &["commit-tree", "-p", "main", "-m", "evil", &tree]);
    let _ = git(&site, &["update-ref", "refs/heads/main", &commit]);
    let refused = site.git.sign(&site.origin, "main", &signer("ana")).unwrap();
    let expected = Expected {
        signer: Some("admin:ana"),
        key: Some("ana"),
        path: Some("evil\x1b[2J.md"),
        ..anonymous(
            "refused_path",
            "it changes evil\\u{1b}[2J.md, which cannot be part of a site",
        )
    };
    let stderr = assert_refused(&site, refused.as_str(), &expected);
    assert!(!stderr.contains('\x1b'), "{stderr}");
}

#[test]
fn a_refused_commit_stops_its_branch_only_and_removing_it_recovers() {
    let site = Site::new(TWO);
    assert_status(&site.pull(&[]), 0);
    let good = site.commit("main", &[("index.md", b"good\n")]);
    let bad = unsigned(&site, &[("index.md", b"bad\n")]);
    let _ = site.commit("main", &[("index.md", b"after\n")]);
    let staging = site.commit("staging", &[("index.md", b"staging\n")]);
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let (from, to) = (short(&site.trusted), short(&good));
    let expected = format!(
        "production  main     {from} → {to}  fast-forward, 1 verified\n            \
         refused {}: it is not signed\n\
         staging     staging  {from} → {}  fast-forward, 1 verified\n\
         working copy updated to main {to}\n",
        short(&bad),
        short(&staging),
    );
    assert_eq!(text(&output.stdout), expected);
    let index = site.repository().join("index.md");
    assert_eq!(fs::read(&index).unwrap(), b"good\n");
    // Integrity is sound: nothing refused is served.
    assert_status(&site.whisper(&["integrity"], &[], None), 0);
    let _ = git(&site, &["reset", "--quiet", "--hard", &good]);
    let fixed = site.commit("main", &[("index.md", b"fixed\n")]);
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 0);
    let json = json(&output);
    assert_eq!(json["branches"][0]["status"], "fast_forward");
    assert_eq!(json["branches"][0]["after"], fixed.as_str());
    assert_eq!(json["branches"][0]["verified"], 1);
    assert_eq!(fs::read(&index).unwrap(), b"fixed\n");
}

#[test]
fn a_branch_with_another_root_is_not_created() {
    let site = Site::new(TWO);
    let _ = git(&site, &["checkout", "--quiet", "--orphan", "other"]);
    let _ = git(&site, &["commit", "--quiet", "-m", "other root"]);
    let root = site
        .git
        .sign(&site.origin, "other", &signer("ana"))
        .unwrap();
    let root = root.as_str();
    let _ = git(&site, &["update-ref", "refs/heads/staging", root]);
    let _ = git(&site, &["checkout", "--quiet", "main"]);
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "staging     staging  —             not created\n            refused {}: it does not \
             descend from the trusted commit or a verified commit\n",
            short(root)
        )),
        "{stdout}"
    );
    let json = json(&site.pull(&["--format", "json"]));
    let staging = &json["branches"][1];
    assert_eq!(staging["status"], "missing");
    assert_eq!(staging["after"], Value::Null);
    assert_eq!(staging["remote"], root);
    assert_eq!(staging["refusal"]["reason"], "unrelated_history");
}

// The policy governs its own changes (User Story 2).

#[test]
fn an_admin_is_added_by_another_and_removed_for_later_commits_only() {
    let site = Site::new(ONE);
    let mut people = PEOPLE.to_vec();
    people.push(("cy", "author"));
    let with_cy = identities(&people);
    let added = site.commit_by("cy", "main", &[(IDENTITIES, with_cy.as_bytes())]);
    let key = fingerprint("cy");
    assert_refused(
        &site,
        &added,
        &Expected {
            key: Some("cy"),
            ..anonymous(
                "unknown_signer",
                &format!("key {key} belongs to no admin in the policy"),
            )
        },
    );
    let _ = git(&site, &["reset", "--quiet", "--hard", &site.trusted]);
    let _ = site.commit("main", &[(IDENTITIES, with_cy.as_bytes())]);
    let _ = site.commit_by("cy", "main", &[("content/a.md", b"a")]);
    let without = identities(PEOPLE);
    let removed = site.commit("main", &[(IDENTITIES, without.as_bytes())]);
    let late = site.commit_by("cy", "main", &[("content/a.md", b"b")]);
    let output = site.pull(&["--format", "json"]);
    assert_status(&output, 65);
    let branch = &json(&output)["branches"][0];
    assert_eq!(branch["after"], removed.as_str());
    assert_eq!(branch["verified"], 3);
    assert_eq!(branch["refusal"]["commit"], late.as_str());
    assert_eq!(branch["refusal"]["reason"], "unknown_signer");
}

#[test]
fn an_invalid_policy_is_refused_with_its_problems() {
    let mut site = Site::new(ONE);
    let refused = site.commit("main", &[(IDENTITIES, b"schema = 1\nkind = \"people\"\n")]);
    let stderr = assert_refused(
        &site,
        &refused,
        &Expected {
            signer: Some("admin:ana"),
            key: Some("ana"),
            ..anonymous("invalid_policy", "its policy is invalid")
        },
    );
    assert!(stderr.contains("identities.toml:2:"), "{stderr}");
    assert!(stderr.contains("unsupported-kind"), "{stderr}");
    // An instance told to trust that commit accepts nothing after it.
    site.trusted = refused;
    site.settings(&site.origin.display().to_string(), "");
    fs::remove_dir_all(site.repository()).unwrap();
    let next = site.commit("main", &[("index.md", b"x\n")]);
    let stderr = assert_refused(
        &site,
        &next,
        &Expected {
            key: Some("ana"),
            ..anonymous(
                "invalid_parent_policy",
                "the trusted commit's policy is invalid",
            )
        },
    );
    assert!(stderr.contains("unsupported-kind"), "{stderr}");
}

#[test]
fn a_removed_admin_cannot_turn_a_branch_into_their_own_line() {
    let site = Site::new(ONE);
    let people = [("ana", "administrator disabled"), ("cy", "administrator")];
    let removed = site.commit("main", &[(IDENTITIES, identities(&people).as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    // `ana` starts from the trusted commit, where they were an administrator, and merges `main`.
    let _ = git(&site, &["branch", "own", &site.trusted]);
    let _ = site.commit("own", &[("index.md", b"mine\n")]);
    let _ = site.git.merge(&site.origin, "own", "main").unwrap();
    let merge = site.git.sign(&site.origin, "own", &signer("ana")).unwrap();
    let _ = git(&site, &["update-ref", "refs/heads/main", merge.as_str()]);
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "refused {}: it merges the branch into another line of history; rebase, or merge \
             into the branch instead\n",
            merge.short()
        )),
        "{stdout}"
    );
    let held = site.git.head(&site.repository(), "main").unwrap();
    assert_eq!(held.as_str(), removed);
}

// The trusted commit (User Story 3).

#[test]
fn a_trusted_commit_must_be_set_and_in_the_remote() {
    let mut site = Site::new(ONE);
    let settings = site.work.join("settings.toml");
    let good = fs::read_to_string(&settings).unwrap();
    // Nothing is contacted, so the missing source is not noticed.
    let gone = good.replace("origin", "nowhere");
    let without = gone.replace("trusted_commit", "#trusted_commit");
    fs::write(&settings, without).unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 78);
    assert_eq!(
        text(&output.stderr),
        "error: `trusted_commit` is not set; name the commit this instance trusts in the \
         instance settings\n"
    );
    fs::write(&settings, gone.replace(&site.trusted, "main")).unwrap();
    let output = site.pull(&[]);
    assert_status(&output, 78);
    assert!(
        text(&output.stderr).contains("trusted_commit"),
        "{}",
        text(&output.stderr)
    );
    site.trusted = "07".repeat(20);
    site.settings(&site.origin.display().to_string(), "");
    let output = site.pull(&[]);
    assert_status(&output, 65);
    assert!(
        text(&output.stderr).contains("trusted commit 070707070707"),
        "{}",
        text(&output.stderr)
    );
    assert!(!site.repository().exists());
}

// Branches moved by hand (User Story 4).

#[test]
fn a_branch_moved_by_hand_is_reported_then_restored() {
    let site = Site::new(TWO);
    let refused = unsigned(&site, &[("index.md", b"by hand\n")]);
    assert_status(&site.pull(&[]), 65);
    let repository = site.repository();
    let moved = ["update-ref", "refs/heads/main", &refused];
    let _ = site.git.run(&repository, &moved).unwrap();
    let output = site.whisper(&["integrity"], &[], None);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.ends_with(&format!(
            "unverified branch: main at {} (environment production)\n\
             1 problem: the repository is not sound\n",
            short(&refused)
        )),
        "{stdout}"
    );
    let output = site.whisper(&["integrity", "--format", "json"], &[], None);
    assert_status(&output, 65);
    assert_eq!(
        json(&output)["problems"],
        serde_json::json!([{
            "kind": "unverified_branch",
            "environment": "production",
            "branch": "main",
            "commit": refused,
        }])
    );
    let output = site.pull(&[]);
    assert_status(&output, 65);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "{} → {}  restored\n",
            short(&refused),
            short(&site.trusted)
        )),
        "{stdout}\n{}",
        text(&output.stderr)
    );
    let index = repository.join("index.md");
    assert_eq!(fs::read(index).unwrap(), b"hello\n");
    assert_status(&site.whisper(&["integrity"], &[], None), 0);
}

/// specs/029-extension-configuration FR-008: a person whom a rule lets change the settings of one
/// extension changes these and nothing else, and one whom a rule lets change those for `staging`, the same.
#[test]
fn a_signer_of_settings_changes_these_and_nothing_else() {
    let mut site = Site::new(ONE);
    let roles = "schema = 1\nkind = \"roles\"\n\n[roles.administrator]\n\
                 grants = [{ action = \"policy.change\" }]\n\n[roles.shopkeeper]\n\n[roles.tester]\n";
    let signers = "schema = 1\nkind = \"signers\"\n\n[[rules]]\npaths = [\"*\"]\n\
                   roles = [\"administrator\"]\n\n[[rules]]\npaths = [\"settings/acme/shop/*\"]\n\
                   roles = [\"shopkeeper\"]\n\n[[rules]]\n\
                   paths = [\"settings/*/settings.staging.toml\"]\nroles = [\"tester\"]\n";
    let people = identities(&[
        ("ana", "administrator"),
        ("bo", "shopkeeper"),
        ("cy", "tester"),
    ]);
    site.trusted = site.commit(
        "main",
        &[
            ("policy/roles.toml", roles.as_bytes()),
            ("policy/signers.toml", signers.as_bytes()),
            (IDENTITIES, people.as_bytes()),
        ],
    );
    site.settings(&site.origin.display().to_string(), "");
    let start = site.trusted.clone();
    let shared = "settings/acme/shop/settings.toml";
    let own = "settings/acme/shop/settings.staging.toml";
    for (name, path, permitted) in [
        ("bo", shared, true),
        ("bo", own, true),
        ("bo", "settings/acme/other/settings.toml", false),
        ("bo", "site.toml", false),
        ("bo", "extensions/acme/shop/extension.toml", false),
        ("bo", "policy/grants.toml", false),
        ("cy", own, true),
        ("cy", shared, false),
        ("cy", "settings/acme/shop/settings.production.toml", false),
    ] {
        // The files that the commit before added are not part of the next one.
        let _ = git(&site, &["reset", "--hard", &start]);
        let _ = fs::remove_dir_all(site.repository());
        let tip = site.commit_by(name, "main", &[(path, b"schema = 1\n")]);
        if permitted {
            let output = site.pull(&[]);
            assert_status(&output, 0);
            let head = site.git.head(&site.repository(), "HEAD").unwrap();
            assert_eq!(head.as_str(), tip, "{name} {path}");
        } else {
            let id = format!("admin:{name}");
            let key = fingerprint(name);
            let output = site.pull(&["--format", "json"]);
            assert_status(&output, 65);
            let json = json(&output);
            let refusal = json.pointer("/branches/0/refusal").unwrap();
            assert_eq!(refusal["reason"], "not_authorized", "{name} {path}");
            assert_eq!(refusal["path"], path);
            assert_eq!(
                (&refusal["signer"], &refusal["key"]),
                (&id.into(), &key.into())
            );
        }
    }
}
