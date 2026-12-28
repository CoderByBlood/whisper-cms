//! Process tests of who may tell whom (specs/081-plugin-events US4,
//! contracts/configuration.md, *Reports*).

use std::fs;

use serde_json::{Value, json};
use testkit::packages::{Package, modules};

use crate::events::by_whom;
use crate::extension_load::told;
use crate::extensions::Shop;
use crate::proposals::site;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::tellers::{COUNTS, VIEWED, counter, plugin, shop, viewed};

/// The policy that grants each of these extensions these capabilities, beside `log`.
pub fn grants(of: &[(&str, &[&str])]) -> String {
    let entries = of.iter().map(|(id, granted)| {
        let granted: Vec<_> = granted.iter().map(|one| format!(", \"{one}\"")).collect();
        format!(
            "\n[grants.\"{id}\"]\ncapabilities = [\"log\"{}]\n",
            granted.concat()
        )
    });
    let entries: Vec<_> = entries.collect();
    format!("schema = 1\nkind = \"grants\"\n{}", entries.concat())
}

/// A plugin that emits when the server starts, and the page of an item is asked for.
fn both() -> Package {
    let (start, page) = (viewed(1), viewed(2));
    let started = domain::extension::EventName::SystemStarted.number();
    let resolved = domain::extension::EventName::ContentResolved.number();
    let actions = [(started, "emit", &*start), (resolved, "emit", &*page)];
    let events = ["system.started", "content.resolved"];
    let module = modules::acting(&actions, "");
    plugin("acme/shop", &events, VIEWED, &module)
}

/// Scenarios 1 and 2.
#[test]
fn a_report_lists_what_a_plugin_emits_and_listens_to_with_every_value() {
    let shop = Shop::new();
    let folder = shop.offer("shop", &both());
    let (report, errors) = shop.run(&["validate", &folder], 0);
    let emits = "emits\n  product.viewed  Someone looks at a product.\n    \
                 note     text?\n    price    number\n    product  text\n";
    assert!(report.ends_with(emits), "{report}");
    assert!(
        report.contains("\n  emit-events  optional  send events to other plugins"),
        "{report}"
    );
    assert_eq!(errors, "");
    let extension = shop.report(&["validate", &folder], 0)["extension"].clone();
    let value = |name: &str, of: &str, optional: bool| -> Value {
        json!({ "name": name, "type": of, "optional": optional })
    };
    let expected = json!([{
        "name": "product.viewed",
        "description": "Someone looks at a product.",
        "values": [
            value("note", "text", true),
            value("price", "number", false),
            value("product", "text", false),
        ],
    }]);
    assert_eq!(extension["emits"], expected);
    assert_eq!(extension["listens"], json!([]));

    let folder = shop.offer("stats", &counter("acme/stats"));
    let listens = "listens to\n  acme/shop:product.viewed  required\n    price  number\n";
    let site = ["--site", "site/repository"];
    let install = [&["install", &folder], &site[..]].concat();
    for args in [&["validate", &folder][..], &install] {
        let (report, _) = shop.run(args, 0);
        assert!(report.ends_with(listens), "{report}");
    }
    let report = shop.report(&["validate", &folder], 0);
    let expected = json!([{
        "name": "acme/shop:product.viewed",
        "need": "required",
        "values": [value("price", "number", false)],
    }]);
    assert_eq!(report["extension"]["listens"], expected);
    assert_eq!(report["notices"], json!([]));
}

/// Scenario 5, alone and with a site.
#[test]
fn a_plugin_that_is_told_nothing_of_requests_gets_a_notice() {
    let shop = Shop::new();
    let blind = Package::plugin("acme/stats", "1.0.0")
        .stating(COUNTS)
        .with("module.wasm", &modules::acting(&[], ""))
        .signed(&crate::extensions::acme());
    let folder = shop.offer("blind", &blind.unwrap());
    let (_, errors) = shop.run(&["validate", &folder], 0);
    let start = "notice[requests-not-observed]: the plugin `acme/stats` gets from other plugins \
                 only what they send while the server starts or stops";
    assert!(errors.starts_with(start), "{errors}");
    assert!(errors.contains("it does not request it"), "{errors}");
    let report = shop.report(&["validate", &folder], 0);
    assert_eq!(report["notices"][0]["code"], "requests-not-observed");

    let folder = shop.offer("stats", &counter("acme/stats"));
    let args = ["validate", &folder, "--site", "site/repository"];
    let (_, errors) = shop.run(&args, 0);
    assert!(errors.contains("the policy does not grant it"), "{errors}");
    let policy = shop.site().join("policy/grants.toml");
    fs::write(policy, grants(&[("acme/stats", &["observe-requests"])])).unwrap();
    let (_, errors) = shop.run(&args, 0);
    assert_eq!(errors, "");
}

/// Scenarios 3, 4, and 6: what is told while a server runs, and what it says of it at its start.
#[test]
fn a_server_tells_each_only_what_it_may_hear() {
    let (emitter, sees, blind) = (both(), counter("acme/sees"), counter("acme/blind"));
    let packages = [
        ("acme/shop", &emitter),
        ("acme/sees", &sees),
        ("acme/blind", &blind),
    ];
    let site = site(&packages);
    let grant = |shop: &[&str]| {
        let sees: &[&str] = &["observe-requests"];
        let all = [
            ("acme/shop", shop),
            ("acme/sees", sees),
            ("acme/blind", &[]),
        ];
        site.commit("main", &[("policy/grants.toml", grants(&all).as_bytes())]);
    };
    grant(&["observe-requests", "emit-events"]);
    let line =
        "\ntold        acme/shop:product.viewed acme/blind (not during requests) acme/sees\n";
    let (report, _) = told(&site);
    assert!(report.contains(line), "{report}");
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let expected = json!([{
        "event": "acme/shop:product.viewed",
        "subscribers": [
            { "extension": "acme/blind", "during_requests": false },
            { "extension": "acme/sees", "during_requests": true },
        ],
    }]);
    assert_eq!(server.report["extensions"]["plugin_events"], expected);
    assert_eq!(server.get("/about/").status, 200);
    let log = server.log_with(&["extension=acme/sees text=", r#"\"price\":2"#]);
    let said = |id: &str, price: u32| {
        let text =
            format!(r#"{{"event":"acme/shop:product.viewed","data":{{"price":{price}.0}}}}"#);
        (id.to_owned(), text)
    };
    let expected = [
        said("acme/blind", 1),
        said("acme/sees", 1),
        said("acme/sees", 2),
    ];
    assert_eq!(by_whom(&log), expected, "{log}");
    server.kill();

    // Without the right to emit, nothing is sent, and the emitter goes on.
    grant(&["observe-requests"]);
    let server = Serving::pulled(&site, &[]);
    assert_eq!(server.get("/about/").status, 200);
    assert_eq!(by_whom(&server.log()), []);
}

#[test]
fn validate_says_that_nobody_will_hear_of_one_that_may_not_emit() {
    let site = Shop::new();
    for (name, package) in [
        ("shop", shop("acme/shop", &[], "")),
        ("stats", counter("acme/stats")),
    ] {
        let folder = site.site().join("extensions/acme").join(name);
        package.write(&folder).unwrap();
    }
    let observing: &[&str] = &["observe-requests", "propose-responses"];
    let emitting = [observing, &["emit-events"]].concat();
    let check = |shop: &[&str], stats: &[&str]| -> Vec<(String, String)> {
        let policy = grants(&[("acme/shop", shop), ("acme/stats", stats)]);
        fs::write(site.site().join("policy/grants.toml"), policy).unwrap();
        let args = ["validate", "--site", "site/repository", "--format", "json"];
        let output = site.whisper(&args, &[]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["valid"], true, "{report}");
        let notices = report["notices"].as_array().unwrap().iter();
        let text = |one: &Value| one.as_str().unwrap().to_owned();
        notices
            .map(|one| (text(&one["code"]), text(&one["message"])))
            .collect()
    };
    assert_eq!(check(&emitting, observing), []);
    let found = check(observing, observing);
    let codes: Vec<_> = found.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["optional-not-granted", "never-emitted"]);
    let message = "the plugin `acme/stats` listens to `acme/shop:product.viewed`, which is never \
                   sent, as the policy does not grant `acme/shop` the capability `emit-events`";
    assert_eq!(found[1].1, message);

    let found = check(&emitting, &["propose-responses"]);
    let codes: Vec<_> = found.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["optional-not-granted", "requests-not-observed"]);
    let message = &found[1].1;
    assert!(
        message.contains("the policy does not grant it"),
        "{message}"
    );

    // Of an event that is never sent and does not fit, only the second is said.
    let tables = format!("{COUNTS}[listens.\"acme/shop:gone\"]\nneed = \"optional\"\n");
    let module = modules::acting(&[], "");
    let folder = site.offer("stats", &plugin("acme/stats", &[], &tables, &module));
    let install = ["install", &folder, "--replace", "--site", "site/repository"];
    let of = |report: &Value| -> Vec<String> {
        let notices = report["notices"].as_array().unwrap().iter();
        notices
            .map(|one| one["code"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = ["events-left-out", "never-emitted", "requests-not-observed"];
    check(observing, &["propose-responses"]);
    assert_eq!(of(&site.report(&install, 0)), all);
    let found = check(observing, &["propose-responses"]);
    let codes = found.iter().map(|(code, _)| code.as_str());
    let codes: Vec<_> = codes
        .filter(|code| *code != "optional-not-granted")
        .collect();
    assert_eq!(codes, all);
}
