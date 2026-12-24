//! Process tests that a granted service is one like every other, whatever it is
//! (specs/028-outbound-network US6; constitution V.6 and VI).

use std::fs;

use testkit::packages::Package;
use testkit::packages::services::Calling;
use testkit::service::Answering;

use crate::extensions::{Shop, acme};
use crate::proposals::{RequestReceived, site};
use crate::services::{SENT, declared, head, plugin, received, service, unsigned};
use crate::serving::Serving;

/// A service that has nothing to do with models.
const OTHER: &str = "api.mail.example";
/// Providers of models.
const PROVIDERS: [&str; 5] = [
    "api.anthropic.com",
    "api.openai.com",
    "generativelanguage.googleapis.com",
    "api.mistral.ai",
    "openrouter.ai",
];

/// How the lines begin that differ with every package and site.
const OWN: [&str; 3] = ["files ", "package ", "in "];

/// A service that the plugin does not call.
const BESIDE: &str = "spam.example";

/// A plugin that calls `host` after each page, with a key, and declares another service.
fn asking(host: &str) -> Package {
    let head = head(host, "POST", "/v1/messages", "");
    let calling = Calling {
        at_events: &[(SENT, &[(&head, b"{}")])],
        ..Calling::default()
    };
    let tables = declared(host, "description = \"Helps.\"\nkey = { bearer = \"key\" }");
    unsigned("acme/shop", &(tables + &declared(BESIDE, "")), &calling)
}

/// What each command says of `shop`, a plugin with the service `host`, which the site grants if
/// `granted`, without what differs with every package.
fn reports(host: &str, shop: &Package, granted: bool) -> [String; 2] {
    let shops = Shop::new();
    let folder = shops.offer("shop", shop);
    if granted {
        let grants = format!(
            "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
             capabilities = [\"call-services\", \"log\", \"observe-requests\"]\n\
             services = [\"{host}\"]\n"
        );
        assert!(fs::write(shops.site().join("policy/grants.toml"), grants).is_ok());
    }
    let site = ["--site", "site/repository"];
    let said = |args: &[&str]| shops.run(&[args, &site].concat(), 0).0;
    let validated = said(&["validate", &folder]);
    let installed = said(&["install", &folder]);
    [validated, installed].map(|text| {
        // Each package has its size and its hash, and each site its folder.
        let lines = text
            .lines()
            .filter(|line| !OWN.iter().any(|own| line.starts_with(own)));
        let lines: Vec<_> = lines.collect();
        lines.join("\n").replace(host, OTHER)
    })
}

/// Scenarios 1 and 2: nothing says that a host is one of a model, and nothing treats it as such.
#[test]
fn reports_and_grants_are_those_of_every_other_host() {
    for granted in [false, true] {
        let reports = |host| reports(host, &asking(host).signed(&acme()).unwrap(), granted);
        let expected = reports(OTHER);
        assert!(expected[0].contains(OTHER), "{}", expected[0]);
        for host in PROVIDERS {
            assert_eq!(reports(host), expected, "{host}, granted: {granted}");
        }
    }
}

/// Scenario 2: a server that grants only another service refuses the call in the same words.
#[test]
fn a_call_that_is_not_granted_is_refused_for_every_host() {
    let [other, provider] = [OTHER, "api.openai.com"].map(|host| {
        let shop = asking(host).signed(&acme()).unwrap();
        let site = site(&[("acme/shop", &shop)]);
        let grants = format!(
            "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
             capabilities = [\"call-services\", \"log\", \"observe-requests\"]\n\
             services = [\"{BESIDE}\"]\n"
        );
        site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
        let server = Serving::start(&site, &[]);
        assert_eq!(server.get("/about/").status, 200);
        let log = server.log_with(&["a service was refused"]);
        let line = log
            .lines()
            .find(|line| line.contains("a service was refused"));
        let line = line.unwrap_or_default().replace(host, OTHER);
        line.split_once(' ').map(|(_, rest)| rest.to_owned())
    });
    assert!(other.is_some(), "no refusal in the log");
    assert_eq!(provider, other);
}

/// Scenario 1, with a service in the place of the provider: what it says is text like any other.
#[test]
fn what_a_model_says_is_told_as_every_other_answer() {
    let answer = br#"{"content":[{"type":"text","text":"A red bicycle."}]}"#;
    let kind = "Content-Type: application/json\r\n";
    let (_model, host) = service(vec![Answering::with("200 OK", kind, answer)]);
    let ask = head(&host, "POST", "/v1/messages", "");
    let calling = Calling {
        at_events: &[(SENT, &[(&ask, b"{}")])],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let page = server.get("/about/");
    assert_eq!(page.status, 200);
    let log = server.log_with(&["A red bicycle."]);
    assert!(log.contains("A red bicycle."), "{log}");
    assert_eq!(
        server.get("/about/").text(),
        page.text(),
        "no page has any of it"
    );
}

/// Scenario 3: there is no function for models, so no grant of a service can lead to them.
#[test]
fn a_module_that_wants_the_model_gateway_is_not_loaded() {
    let wants = testkit::packages::modules::text(
        r#"(module (import "whispercms:models" "ask" (func (param i32 i32) (result i32)))
            (memory (export "memory") 1)
            (func (export "whispercms_event") (param i32 i32)))"#,
    );
    let calling = Calling {
        at_events: &[(SENT, &[])],
        ..Calling::default()
    };
    let shop = unsigned("acme/shop", &declared(OTHER, ""), &calling);
    let shop = shop.with("module.wasm", &wants).signed(&acme()).unwrap();
    let shops = Shop::new();
    let folder = shops.offer("shop", &shop);
    let (_, problems) = shops.run(&["validate", &folder], 65);
    assert!(problems.contains("whispercms:models"), "{problems}");
}

/// Scenario 4: no service answers, and nobody who reads notices.
#[test]
fn pages_are_served_without_any_service() {
    let (silent, first) = service(vec![Answering::Silent]);
    let (closed, second) = service(vec![Answering::Echo]);
    drop(closed);
    let heads = [&first, &second].map(|host| head(host, "POST", "/v1/messages", ""));
    let calls = heads.each_ref().map(|head| (head.as_str(), &b"{}"[..]));
    let calling = Calling {
        at_events: &[(RequestReceived.number(), &calls)],
        ..Calling::default()
    };
    let tables = declared(&first, "") + &declared(&second, "");
    let shop = plugin("acme/shop", &tables, &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    for _ in 0..5 {
        assert_eq!(server.get("/about/").status, 200);
    }
    assert_ne!(received(&silent, 1).len(), 0);
    for _ in 0..5 {
        assert_eq!(server.get("/about/").status, 200);
    }
}
