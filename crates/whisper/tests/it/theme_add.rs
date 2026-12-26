//! `whisper theme add`, and what `whisper init` does with the default theme
//! (specs/032-default-theme/contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;
use std::path::Path;

use serde_json::Value;
use testkit::packages::Package;

use crate::default_theme::{DEFAULT, VERSION, packaged, shown_by_default, test_site};
use crate::extensions::{Shop, acme, contents, publishers};
use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::assert_status;
use crate::type_list::conforms;

/// Runs `whisper theme add` for the working copy of `shop`, which must end with `status`.
fn add(shop: &Shop, status: i32) -> String {
    let output = shop.whisper(&["theme", "add"], &[]);
    assert_status(&output, status);
    text(if status == 0 {
        &output.stdout
    } else {
        &output.stderr
    })
}

/// The JSON report of the same, checked against its schema.
fn report(shop: &Shop, status: i32) -> Value {
    let site = shop.site().display().to_string();
    let args = ["theme", "add", "--site", &site, "--format", "json"];
    let output = shop.whisper(&args, &[]);
    assert_status(&output, status);
    assert_eq!(text(&output.stderr), "");
    let report: Value = serde_json::from_str(&text(&output.stdout)).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../docs/schemas/theme-add.schema.json"
    ))
    .unwrap();
    let part = usize::from(report["outcome"] == "refused");
    conforms(&schema, &schema["oneOf"][part], &report, "$");
    report
}

/// The kind of change of each part of the site in `report`.
fn changes(report: &Value) -> [&str; 4] {
    ["package", "publisher", "grants", "setting"]
        .map(|part| report[part]["change"].as_str().unwrap())
}

/// Puts `package` where the default theme is.
fn put(shop: &Shop, package: &Package) {
    let folder = shop.site().join("extensions/whispercms/default");
    let _ = fs::remove_dir_all(&folder);
    package.write(&folder).unwrap();
}

/// Has `shop` trust `acme`'s key as that of `whispercms`.
fn trust_another(shop: &Shop) {
    shop.trust(&publishers(&[("whispercms", &acme())]));
}

#[test]
fn a_site_gets_the_theme_once() {
    let shop = Shop::new();
    let toml = shop.site().join("site.toml");
    let before = fs::read_to_string(&toml).unwrap();
    let said = add(&shop, 0);
    let site = Shop::shown(&shop.site());
    assert!(
        said.starts_with(&format!("added the theme {DEFAULT} {VERSION}\n")),
        "{said}"
    );
    for path in [
        "extensions/whispercms/default",
        "policy/whispercms-publisher.toml",
        "policy/whispercms-grants.toml",
        "site.toml",
    ] {
        let path = path
            .split('/')
            .fold(Path::new(&site).to_path_buf(), |all, part| all.join(part));
        assert!(
            said.contains(&format!("\n  {}\n", path.display())),
            "{path:?}: {said}"
        );
    }
    assert!(said.contains("\nTo take it back, "), "{said}");
    assert!(
        said.ends_with("once it is committed and a server starts with that commit.\n"),
        "{said}"
    );
    let after = fs::read_to_string(&toml).unwrap();
    let named = "[site]\ntheme = \"whispercms/default\"\n";
    assert_eq!(after, before.replacen("[site]\n", named, 1));
    let valid = shop.whisper(&["validate"], &[]);
    assert_status(&valid, 0);

    let all = contents(&shop.site());
    let again = report(&shop, 0);
    assert_eq!(again["outcome"], "unchanged");
    assert_eq!(changes(&again), ["unchanged"; 4]);
    assert_eq!(
        add(&shop, 0),
        format!("{DEFAULT} {VERSION} is in the site already; nothing was changed\n")
    );
    assert_eq!(contents(&shop.site()), all);
}

#[test]
fn only_what_is_missing_is_added_and_another_theme_stays() {
    let shop = Shop::new();
    let toml = shop.site().join("site.toml");
    let text = fs::read_to_string(&toml).unwrap();
    let other = text.replacen("[site]\n", "[site]\ntheme = \"acme/gallery\"\n", 1);
    fs::write(&toml, &other).unwrap();
    let added = report(&shop, 0);
    assert_eq!(added["outcome"], "added");
    assert_eq!(changes(&added), ["added", "added", "added", "left"]);
    assert_eq!(added["setting"]["before"], "acme/gallery");
    assert_eq!(fs::read_to_string(&toml).unwrap(), other);

    fs::remove_file(shop.site().join("policy/whispercms-grants.toml")).unwrap();
    let said = add(&shop, 0);
    assert!(said.contains("whispercms-grants.toml"), "{said}");
    assert!(!said.contains("whispercms-publisher.toml"), "{said}");
    assert!(
        said.ends_with(
            "The site is still shown through acme/gallery. To use the default theme, write in \
             site.toml:\n  theme = \"whispercms/default\"\n"
        ),
        "{said}"
    );
}

#[test]
fn what_the_owner_changed_or_does_not_trust_is_never_replaced() {
    let shop = Shop::new();
    let changed = packaged().with("templates/home.html", b"mine");
    put(&shop, &changed);
    let refused = |reason: &str| {
        let before = contents(&shop.site());
        assert_eq!(report(&shop, 1)["reason"], reason);
        assert_eq!(contents(&shop.site()), before, "{reason}");
    };
    refused("package-changed");
    trust_another(&shop);
    refused("publisher-differs");
    let said = add(&shop, 1);
    assert!(said.starts_with("error: "), "{said}");
}

#[test]
fn what_is_no_site_or_an_invalid_one_is_refused() {
    let shop = Shop::new();
    let work = shop.work().display().to_string();
    let output = shop.whisper(&["theme", "add", "--site", &work], &[]);
    assert_status(&output, 66);
    let missing = shop.work().join("missing").display().to_string();
    let output = shop.whisper(&["theme", "add", "--site", &missing], &[]);
    assert_status(&output, 66);
    let toml = shop.site().join("site.toml");
    let text = fs::read(&toml).unwrap();
    fs::write(&toml, "schema = 9").unwrap();
    assert_eq!(report(&shop, 78)["reason"], "invalid-configuration");
    fs::write(&toml, text).unwrap();
    fs::write(shop.site().join("policy/roles.toml"), "schema = 9").unwrap();
    assert_eq!(report(&shop, 78)["reason"], "invalid-policy");
}

#[test]
fn a_site_that_cannot_take_the_theme_says_why() {
    let shop = Shop::new();
    let wrong = shop.whisper(&["theme", "add", "--settings", "missing.toml"], &[]);
    assert_status(&wrong, 78);
    // The key is trusted as somebody else's.
    let key = include_str!("../../default-theme/publisher.pub");
    let policy = format!(
        "schema = 1\nkind = \"publishers\"\n\n[publishers.other]\nkeys = [\"{}\"]\n",
        key.trim_end()
    );
    let file = shop.site().join("policy/other.toml");
    fs::write(&file, policy).unwrap();
    let before = contents(&shop.site());
    let refused = report(&shop, 78);
    assert_eq!(refused["reason"], "invalid-policy");
    assert!(refused.to_string().contains("duplicate-key"), "{refused}");
    assert_eq!(contents(&shop.site()), before);
    fs::remove_file(file).unwrap();
    let policies = contents(&shop.site().join("policy"));
    // There is no line `[site]` after which the setting could be, though the table is there.
    let toml = shop.site().join("site.toml");
    let text = fs::read_to_string(&toml).unwrap();
    fs::write(&toml, text.replacen("[site]", "[\"site\"]", 1)).unwrap();
    assert_eq!(report(&shop, 1)["reason"], "not-added");
    assert_eq!(contents(&shop.site().join("policy")), policies);
    fs::write(&toml, text).unwrap();
    // What should be a repository is none that can be read.
    fs::write(shop.site().join(".git/config"), "[").unwrap();
    assert_eq!(report(&shop, 66)["reason"], "no-site");
}

#[test]
fn a_working_copy_that_cannot_be_written_is_left_as_it_was() {
    let shop = Shop::new();
    let policy = shop.site().join("policy");
    let original = fs::metadata(&policy).unwrap().permissions();
    let mut locked = original.clone();
    locked.set_readonly(true);
    fs::set_permissions(&policy, locked).unwrap();
    // Some systems (Windows directories, or running as root) ignore the read-only flag.
    if fs::write(policy.join("probe"), "x").is_err() {
        let before = contents(&shop.site());
        assert_eq!(report(&shop, 73)["reason"], "unwritable");
        assert_eq!(contents(&shop.site()), before);
    }
    fs::set_permissions(&policy, original).unwrap();
}

/// FR-004: the site has its own copy, so the package that it has is the one that is served.
#[test]
fn a_server_shows_the_theme_that_the_command_added() {
    let site = shown_by_default(&test_site());
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["theme"]["id"], DEFAULT);
    assert_eq!(server.report["theme"]["state"], "active");
    assert!(server.get("/").text().contains("id=\"mode\""));
}
