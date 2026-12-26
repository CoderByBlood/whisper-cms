//! Process tests of `whisper component list` (specs/036-content-components contracts/whisper-cli.md).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::process::Output;

use serde_json::{Value, json};

use crate::components::{add_shop, commit_texts, plain};
use crate::process::{command, text};
use crate::searching::post;
use crate::site::{Sandbox, arg};
use crate::site_repository::{Site, assert_status};
use crate::type_list::conforms;

/// A site with the plugin `acme/shop`, whose components a post and a pattern use, and with one that is missing.
fn site() -> Site {
    let site = plain(
        &[
            (
                "soup",
                "<acme-shop-facts time=\"5\" />\n\n<acme-shop-notice>\n\nHot\n\n</acme-shop-notice>\n\n\
                 <acme-shop-facts time=\"6\" />\n",
            ),
            ("old", "<other-gallery-row />\n"),
        ],
        &[(
            "content/patterns/hot.md",
            "<acme-shop-notice>\n\nHot\n\n</acme-shop-notice>\n",
        )],
    );
    add_shop(&site);
    assert_status(&site.pull(&[]), 0);
    site
}

fn list(site: &Site, args: &[&str]) -> Output {
    site.whisper(&[&["component", "list"], args].concat(), &[], None)
}

/// The JSON listing of `site`, which is as its schema says.
fn listing(site: &Site, args: &[&str]) -> Value {
    let output = list(site, &[args, &["--format", "json"]].concat());
    assert_status(&output, 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schema = include_str!("../../../../docs/schemas/component-list.schema.json");
    let schema: Value = serde_json::from_str(schema).unwrap();
    conforms(&schema, &schema, &report, "$");
    for one in report["components"].as_array().unwrap() {
        assert_eq!(one["component"].is_null(), one["plugin"].is_null());
        if !one["component"].is_null() {
            conforms(
                &schema,
                &schema["$defs"]["component"],
                &one["component"],
                "$",
            );
        }
    }
    report
}

#[test]
fn every_component_is_listed_with_its_values_and_an_example() {
    let site = site();
    let shown = list(&site, &[]);
    assert_status(&shown, 0);
    let shown = text(&shown.stdout);
    let facts = "
acme-shop-facts  For tests (acme/shop)
  time           whole number, from 1 to 100, required
  difficulty     easy or hard

  <acme-shop-facts time=\"1\" />

used 2 times in 1 file

";
    let notice = "
acme-shop-notice  For tests (acme/shop)
  kind            note or warning; \"note\" if left out

  <acme-shop-notice>

  Text

  </acme-shop-notice>

used 2 times in 2 files

";
    for part in [facts, notice, "\nused nowhere\n"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert!(!shown.contains("other-gallery"), "{shown}");
    let report = listing(&site, &[]);
    let all = report["components"].as_array().unwrap();
    assert_eq!(all.len(), 6);
    let facts = all.iter().find(|one| one["tag"] == "acme-shop-facts");
    let facts = facts.unwrap();
    assert_eq!(facts["plugin"], "acme/shop");
    assert_eq!((&facts["used"], &facts["files"]), (&json!(2), &json!(1)));
    assert_eq!(facts["places"], Value::Null);
    assert_eq!(facts["component"]["values"][0]["min"], 1);
}

/// With a name there are the places, also of a component that is missing.
#[test]
fn a_component_is_listed_with_each_place_of_its_use() {
    let site = site();
    let shown = text(&list(&site, &["acme-shop-notice"]).stdout);
    let places =
        "used 2 times in 2 files\n  content/patterns/hot.md:1:1\n  content/posts/soup.md:9:1\n";
    assert!(shown.ends_with(places), "{shown}");
    assert!(!shown.contains("acme-shop-facts"), "{shown}");
    let shown = text(&list(&site, &["other-gallery-row"]).stdout);
    let expected = "other-gallery-row  cannot be shown; `whisper validate` says why\n\n\
                    used 1 time in 1 file\n  content/posts/old.md:7:1\n";
    assert_eq!(shown, expected);
    let report = listing(&site, &["other-gallery-row"]);
    let expected = json!([{
        "tag": "other-gallery-row",
        "plugin": null,
        "component": null,
        "used": 1,
        "files": 1,
        "places": ["content/posts/old.md:7:1"],
    }]);
    assert_eq!(report["components"], expected);
}

/// What the list shows as an example is right as it stands.
#[test]
fn every_example_can_be_used() {
    let site = site();
    let report = listing(&site, &[]);
    let examples = report["components"].as_array().unwrap().iter();
    let examples: Vec<_> = examples
        .map(|one| one["component"]["example"].as_str().unwrap().to_owned())
        .collect();
    let body = examples.join("\n\n");
    let soup = post(28, "soup", "", &body);
    let old = post(27, "old", "", "Text.\n");
    commit_texts(
        &site,
        &[
            ("content/posts/soup.md".to_owned(), soup),
            ("content/posts/old.md".to_owned(), old),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let output = site.whisper(&["validate"], &[], None);
    let told = text(&output.stderr);
    assert!(!told.contains("component"), "{told}");
    let report = listing(&site, &[]);
    for one in report["components"].as_array().unwrap() {
        // The pattern has one more.
        let files = if one["tag"] == "acme-shop-notice" {
            2
        } else {
            1
        };
        assert_eq!(one["files"], files, "{one}");
    }
}

#[test]
fn a_site_can_have_none_and_every_refusal_has_its_status() {
    let bare = plain(&[("a", "Text.\n")], &[]);
    assert_status(&bare.pull(&[]), 0);
    let shown = list(&bare, &[]);
    assert_status(&shown, 0);
    assert_eq!(text(&shown.stdout), "the site has no components\n");
    assert_eq!(listing(&bare, &[])["components"], json!([]));

    let site = site();
    let unknown = list(&site, &["acme-shop-notise"]);
    assert_status(&unknown, 1);
    let told = text(&unknown.stderr);
    assert!(told.contains("did you mean `acme-shop-notice`?"), "{told}");
    let refused = |args: &[&str], status: i32, reason: &str| {
        let output = list(&site, &[args, &["--format", "json"]].concat());
        assert_status(&output, status);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["outcome"], "refused");
        assert_eq!(report["reason"], reason);
    };
    refused(&["acme-shop-notise"], 1, "unknown-component");
    // No option, no variable, and no home to find the default settings in.
    let nowhere = command(&["component", "list"], &[])
        .current_dir(&site.work)
        .output()
        .unwrap();
    assert_status(&nowhere, 2);
    std::fs::write(site.repository().join("site.toml"), "schema = 9\n").unwrap();
    refused(&[], 78, "invalid");
}

/// `--site` reads a repository without any local settings.
#[test]
fn a_repository_can_be_read_without_settings() {
    let site = site();
    let sandbox = Sandbox::new().unwrap();
    let repository = arg(&site.repository());
    let output = sandbox
        .run(&["component", "list", "--site", &repository], &[])
        .unwrap();
    assert_status(&output, 0);
    assert!(text(&output.stdout).contains("acme-shop-day  "));
    let output = sandbox
        .run(&["component", "list", "--site", "nowhere"], &[])
        .unwrap();
    assert_status(&output, 78);
}
