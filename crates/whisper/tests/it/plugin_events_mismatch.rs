//! Process tests of plugins that do not fit each other (specs/081-plugin-events US5, SC-007;
//! contracts/configuration.md, *Site checks*).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use std::fs;

use serde_json::Value;
use testkit::packages::{Package, modules};

use crate::extension_load::told;
use crate::extensions::Shop;
use crate::proposals::site;
use crate::serving::Serving;
use crate::tellers::{counter, plugin, shop};

/// The plugin `acme/stats` that listens to `event` with these settings.
fn listener(event: &str, settings: &str) -> Package {
    let tables = format!("[listens.\"{event}\"]\n{settings}\n");
    plugin("acme/stats", &[], &tables, &modules::acting(&[], ""))
}

/// Each way in which `acme/stats` may not fit `acme/shop`, and what is said of it.
const WRONG: [(&str, &str, &str, &str); 5] = [
    (
        "acme/gone:x",
        "",
        "the plugin that sends it is not installed, or not loaded",
        "install `acme/gone`",
    ),
    (
        "acme/shop:product.view",
        "",
        "that plugin does not declare this event",
        "did you mean `acme/shop:product.viewed`?",
    ),
    (
        "acme/shop:product.viewed",
        "values = { cost = \"number\" }",
        "the event has no value `cost`",
        "that fit each other",
    ),
    (
        "acme/shop:product.viewed",
        "values = { price = \"text\" }",
        "`price` is `number`, and not `text`",
        "that fit each other",
    ),
    (
        "acme/shop:product.viewed",
        "values = { note = \"text\" }",
        "`note` may be missing",
        "that fit each other",
    ),
];

/// What `whisper validate` says of the site of `shop`: the codes and messages of the problems, and of
/// the notices.
fn validate(shop: &Shop) -> [Vec<(String, String)>; 2] {
    let args = ["validate", "--site", "site/repository", "--format", "json"];
    let output = shop.whisper(&args, &[]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let files = report["files"].as_array().unwrap().iter();
    let problems = files.flat_map(|file| file["problems"].as_array().unwrap());
    let said = |one: &Value| {
        let text = |name: &str| one[name].as_str().unwrap().to_owned();
        (
            text("code"),
            format!("{} {}", text("message"), text("help")),
        )
    };
    let notices = report["notices"].as_array().unwrap().iter();
    [problems.map(said).collect(), notices.map(said).collect()]
}

fn trusting_all(shop: &Shop) {
    let all = "capabilities = [\"log\", \"observe-requests\", \"propose-responses\"";
    let policy = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n{all}, \"emit-events\"]\n\n\
         [grants.\"acme/stats\"]\n{all}]\n"
    );
    fs::write(shop.site().join("policy/grants.toml"), policy).unwrap();
}

/// Scenarios 1, 2, and 5 with `validate` and `install`, which names what does not fit and installs it.
#[test]
fn each_mismatch_is_a_problem_of_the_site_and_a_notice_of_the_install() {
    let work = Shop::new();
    trusting_all(&work);
    let site = ["--site", "site/repository"];
    let emitter = work.offer("shop", &shop("acme/shop", &[], ""));
    work.run(&[&["install", &emitter], &site[..]].concat(), 0);
    let fitting = work.offer("fitting", &counter("acme/stats"));
    let args = [&["install", &*fitting, "--replace"], &site[..]].concat();
    assert_eq!(work.report(&args, 0)["notices"], serde_json::json!([]));
    assert_eq!(validate(&work), [vec![], vec![]]);
    for (event, values, why, help) in WRONG {
        for need in ["required", "optional"] {
            let settings = format!("need = \"{need}\"\n{values}");
            let folder = work.offer("stats", &listener(event, &settings));
            let args = [&["install", &*folder, "--replace"], &site[..]].concat();
            let (_, errors) = work.run(&args, 0);
            let [problems, notices] = validate(&work);
            let (code, all) = if need == "required" {
                assert_eq!(notices, []);
                ("events-not-matched", problems)
            } else {
                assert_eq!(problems, []);
                ("events-left-out", notices)
            };
            assert_eq!(all.len(), 1, "{all:?}");
            let (found, text) = &all[0];
            assert_eq!(found, code);
            for part in ["`acme/stats`", event, why, help] {
                assert!(text.contains(part), "{text}");
                assert!(errors.contains(part), "{errors}");
            }
            assert!(errors.starts_with(&format!("notice[{code}]: ")), "{errors}");
        }
    }
}

/// Plugins can be installed in any order, and a new version of the emitter tells whom it leaves behind.
#[test]
fn an_install_tells_of_both_sides() {
    let work = Shop::new();
    trusting_all(&work);
    let site = ["--site", "site/repository"];
    let install = |name: &str, package: &Package| {
        let folder = work.offer(name, package);
        let args = [&["install", &*folder, "--replace"], &site[..]].concat();
        let report = work.report(&args, 0);
        let notices = report["notices"].as_array().unwrap().iter();
        let codes: Vec<_> = notices
            .map(|one| one["code"].as_str().unwrap().to_owned())
            .collect();
        codes
    };
    assert_eq!(
        install("stats", &counter("acme/stats")),
        ["events-not-matched"]
    );
    assert_eq!(install("shop", &shop("acme/shop", &[], "")), [""; 0]);
    let tables = "[emits.\"product.viewed\"]\nvalues = { cost = \"number\" }\n";
    let renamed = plugin(
        "acme/shop",
        &["system.started"],
        tables,
        &modules::acting(&[], ""),
    );
    assert_eq!(install("shop", &renamed), ["events-not-matched"]);
    // Nothing of these two concerns another plugin.
    let other = plugin(
        "acme/other",
        &["system.started"],
        "",
        &modules::acting(&[], ""),
    );
    assert_eq!(install("other", &other), [""; 0]);
    let more = "[emits.\"product.viewed\"]\nvalues = { more = \"text\", price = \"number\" }\n";
    let grown = plugin(
        "acme/shop",
        &["system.started"],
        more,
        &modules::acting(&[], ""),
    );
    assert_eq!(install("shop", &grown), [""; 0]);
    for gone in ["acme/shop", "acme/other"] {
        fs::remove_dir_all(work.site().join("extensions").join(gone)).unwrap();
    }
    let [problems, _] = validate(&work);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, "events-not-matched");
}

/// A plugin is mostly installed before the site grants it what it requires, and its events are compared
/// all the same.
#[test]
fn an_install_tells_of_events_before_anything_is_granted() {
    let work = Shop::new();
    let install = |name: &str, package: &Package| {
        let folder = work.offer(name, package);
        let args = [
            "install",
            &*folder,
            "--replace",
            "--site",
            "site/repository",
        ];
        work.report(&args, 0)["notices"].clone()
    };
    let notices = install("stats", &counter("acme/stats"));
    assert_eq!(notices[0]["code"], "events-not-matched", "{notices}");
    let message = notices[0]["message"].as_str().unwrap();
    assert!(message.contains("is not installed"), "{message}");
    // The report says what is not granted, so no notice repeats it.
    let notices = install("shop", &shop("acme/shop", &[], ""));
    assert_eq!(notices, serde_json::json!([]));
    let tables = "[emits.\"product.viewed\"]\nvalues = { cost = \"number\" }\n";
    let module = modules::acting(&[], "");
    let renamed = plugin("acme/shop", &["system.started"], tables, &module);
    let notices = install("shop", &renamed);
    assert_eq!(notices[0]["code"], "events-not-matched", "{notices}");
}

/// Scenarios 3 and 4.
#[test]
fn a_server_starts_without_a_plugin_that_lacks_a_required_event() {
    let emitter = shop("acme/shop", &[], "");
    let (event, values, why, _) = WRONG[3];
    let start = |need: &str| {
        let stats = listener(event, &format!("need = \"{need}\"\n{values}"));
        let site = site(&[("acme/shop", &emitter), ("acme/stats", &stats)]);
        let (_, warnings) = told(&site);
        assert!(warnings.contains(why), "{warnings}");
        let server = Serving::start(&site, &[]);
        assert_eq!(server.get("/about/").status, 200);
        let extensions = server.report["extensions"].clone();
        assert_eq!(extensions["plugin_events"], serde_json::json!([]));
        let mut loaded = extensions["loaded"].as_array().unwrap().iter();
        let loaded = loaded.any(|one| one["id"] == "acme/stats");
        let refused = extensions["refused"].clone();
        (
            warnings,
            loaded,
            refused,
            server.report["fingerprint"].clone(),
        )
    };
    let (warnings, loaded, refused, required) = start("required");
    let text = "warning: the extension extensions/acme/stats is not loaded: the plugin `acme/stats` \
                needs the event `acme/shop:product.viewed`";
    assert!(warnings.contains(text), "{warnings}");
    assert!(!loaded);
    assert_eq!(refused[0]["reason"], "events-not-matched");
    let (warnings, loaded, refused, optional) = start("optional");
    let text = "warning: the plugin `acme/stats` can use the event `acme/shop:product.viewed`, and \
                runs without it";
    assert!(warnings.contains(text), "{warnings}");
    assert!(loaded);
    assert_eq!(refused, serde_json::json!([]));
    assert_ne!(required, optional);
}
