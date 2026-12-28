//! Process tests of what an administrator is told of endpoints, and decides
//! (specs/027-plugin-endpoints US4).

use serde_json::{Value, json};
use testkit::http::Reply;
use testkit::packages::Package;
use testkit::packages::modules::{Handling, Said};

use crate::callers::{SHOP, call, endpoint, plugin, store, unsigned};
use crate::extensions::{Shop, acme};
use crate::proposals::{RequestReceived, insert, plugin as proposer, site};
use crate::sdk::{test_report, tests_project};
use crate::serve::follows_the_schema;
use crate::serving::{Serving, whisper};
use crate::site::arg;
use crate::tellers::counter;

const NAME: &str = "plugin.acme.shop.signing";
const TOLD: Handling<'_> =
    Handling::saying(r#"{"status":200,"type":"application/json"}"#, Said::Request);

/// The tables of a shop with an endpoint for each kind of proof and of method.
fn tables() -> String {
    [
        endpoint("calendar", "GET", "events.ics", ""),
        endpoint(
            "order",
            "POST",
            "orders/{number}",
            "description = \"An order was paid.\"\nheaders = [\"X-Kind\"]\n\
             largest_message = 1000\nproof = { signature = \"github\", secret = \"signing\" }",
        ),
        endpoint(
            "sync",
            "POST",
            "sync",
            "proof = { token = \"X-Token\", secret = \"signing\" }",
        ),
    ]
    .concat()
}

fn shop() -> Package {
    plugin("acme/shop", &tables(), &[TOLD; 3])
}

/// What a report for people has of [`shop`] on the site at `origin`; `state` follows each secret.
fn lines(origin: &str, state: &str) -> String {
    let at = format!("{origin}{SHOP}");
    format!(
        "  calendar  GET, HEAD {at}events.ics\n    anybody can send messages to it\n  \
           order  POST {at}orders/{{number}}\n    An order was paid.\n    sees the headers x-kind\n    \
             messages of up to 1000 bytes\n    \
             needs a signature of the form `github`, made with the secret `{NAME}`{state}\n  \
           sync  POST {at}sync\n    messages of up to 65536 bytes\n    \
             needs the secret `{NAME}` as a token in the header `x-token`{state}\n"
    )
}

/// The same as JSON has it.
fn described(origin: &str) -> Value {
    let at = format!("{origin}{SHOP}");
    json!([
        {
            "name": "calendar",
            "methods": ["GET", "HEAD"],
            "address": format!("{at}events.ics"),
            "description": null,
            "headers": [],
            "largest_message": 0,
            "proof": null,
        },
        {
            "name": "order",
            "methods": ["POST"],
            "address": format!("{at}orders/{{number}}"),
            "description": "An order was paid.",
            "headers": ["x-kind"],
            "largest_message": 1000,
            "proof": { "signature": "github", "token": null, "secret": NAME },
        },
        {
            "name": "sync",
            "methods": ["POST"],
            "address": format!("{at}sync"),
            "description": null,
            "headers": [],
            "largest_message": 65_536,
            "proof": { "signature": null, "token": "x-token", "secret": NAME },
        },
    ])
}

/// Scenario 1.
#[test]
fn a_report_lists_every_address_with_the_proof_it_needs() {
    let shops = Shop::new();
    let folder = shops.offer("shop", &shop());
    let (report, _) = shops.run(&["validate", &folder], 0);
    let expected = format!("endpoints\n{}", lines("", ""));
    assert!(report.ends_with(&expected), "{report}");
    let capability = "serve-endpoints  optional  answer at addresses of its own, to which anybody \
                      on the internet can send messages";
    assert!(report.contains(capability), "{report}");
    let report = shops.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["endpoints"], described(""));
    // The address is complete where the site is known.
    let configuration = std::fs::read_to_string(shops.site().join("site.toml")).unwrap();
    let origin = configuration
        .lines()
        .find_map(|line| line.strip_prefix("base_address = \""))
        .and_then(|rest| rest.split_once("/\""));
    let origin = origin.unwrap().0;
    let expected = format!("endpoints\n{}", lines(origin, ""));
    for command in ["validate", "install"] {
        let args = [command, &folder, "--site", "site/repository"];
        let (report, _) = shops.run(&args, 0);
        assert!(report.ends_with(&expected), "{report}");
        assert!(report.contains("[\"serve-endpoints\"]"), "{report}");
        let report = shops.report(&args, 0);
        assert_eq!(report["extension"]["endpoints"], described(origin));
    }
    // It is as it was, so nothing of it changed.
    let report = shops.report(&["install", &folder, "--site", "site/repository"], 0);
    assert_eq!(report["endpoint_changes"], json!([]));
}

/// What a new version opens is told apart from what was there.
#[test]
fn an_install_tells_how_the_endpoints_changed() {
    let shops = Shop::new();
    let site = ["--site", "site/repository"];
    let folder = shops.offer("shop", &shop());
    shops.run(&[&["install", &folder], &site[..]].concat(), 0);
    // The signed one has another name, and still the same addresses.
    let tables = [
        endpoint("calendar", "GET", "calendar.ics", ""),
        endpoint("paid", "POST", "orders/{id}", ""),
        endpoint("thanks", "GET", "thanks", ""),
    ];
    let new = unsigned("acme/shop", &tables.concat(), &[TOLD; 3])
        .manifest_with("version = \"1.0.0\"", "version = \"1.1.0\"")
        .signed(&acme())
        .unwrap();
    let folder = shops.offer("new", &new);
    let install = [&["install", &folder, "--replace"], &site[..]].concat();
    let (report, errors) = shops.run(&install, 0);
    let expected = "changed endpoints\n  calendar  changed\n  order  removed\n  paid  unproven\n  \
                    sync  removed\n  thanks  added\n";
    assert!(report.ends_with(expected), "{report}");
    let notice = "notice[proof-dropped]: anybody can now send messages to the endpoint `paid` of \
                  `acme/shop`, where the version before needed a proof";
    assert!(errors.contains(notice), "{errors}");
}

/// A server lists what is registered, and whether the secret of each is there.
#[test]
fn a_server_lists_the_endpoints_that_answer() {
    let site = site(&[("acme/shop", &shop())]);
    for (secret, state) in [(false, ", which is not there"), (true, "")] {
        if secret {
            store(&site, NAME, "production", "0123456789abcdef");
        }
        let server = Serving::start(&site, &[]);
        follows_the_schema(&server.report);
        let mut expected = described("http://localhost:8080");
        for one in expected.as_array_mut().unwrap() {
            one["available"] = json!(secret || one["proof"].is_null());
            one["extension"] = json!("acme/shop");
        }
        assert_eq!(server.report["extensions"]["endpoints"], expected);
        drop(server);
        let mut child = whisper(&site, &["serve", "--listen", "127.0.0.1:0"], &[])
            .spawn()
            .unwrap();
        let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut said = String::new();
        while !said.contains("\nserving ") {
            let read = std::io::BufRead::read_line(&mut output, &mut said).unwrap();
            assert_ne!(read, 0, "{said}");
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let expected = lines("http://localhost:8080", state);
        let expected = format!("endpoints   acme/shop\n{expected}");
        assert!(said.contains(&expected), "{said}");
    }
}

/// The endpoints are told before the server listens, also when it then cannot. It ends by itself here.
#[test]
fn a_server_that_cannot_listen_has_told_of_its_endpoints() {
    let one = endpoint(
        "order",
        "POST",
        "orders",
        "proof = { signature = \"standard-webhooks\", secret = \"signing\" }",
    );
    let open = endpoint("calendar", "GET", "events.ics", "");
    let all = plugin("acme/shop", &[open, one].concat(), &[TOLD; 2]);
    let site = site(&[("acme/shop", &all)]);
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = taken.local_addr().unwrap().to_string();
    let run = |format: &str| {
        let args = ["serve", "--listen", &listen, "--format", format];
        let output = whisper(&site, &args, &[]).output().unwrap();
        assert!(!output.status.success());
        [output.stdout, output.stderr].map(|text| String::from_utf8(text).unwrap())
    };
    let store = |secret| store(&site, NAME, "production", secret);
    let [said, warned] = run("human");
    assert!(
        said.contains("the secret `plugin.acme.shop.signing`, which is not there"),
        "{said}"
    );
    assert!(
        warned.contains("no secret `plugin.acme.shop.signing` is stored"),
        "{warned}"
    );
    store("not base64");
    let [_, warned] = run("json");
    assert!(
        warned.contains("the endpoint `order` of acme/shop is not available"),
        "{warned}"
    );
    assert!(!warned.contains("not base64"), "{warned}");
    store("c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0");
    let [said, warned] = run("human");
    assert!(
        said.contains("calendar  GET, HEAD") && !said.contains("not there"),
        "{said}"
    );
    assert!(!warned.contains("is not available"), "{warned}");
}

/// Everything of `reply` that a caller sees but the moment.
fn seen(reply: &Reply) -> (u16, Vec<(String, String)>, String) {
    let headers = reply.headers.iter();
    let headers = headers.filter(|(name, _)| name != "date").cloned();
    (reply.status, headers.collect(), reply.text())
}

/// Scenarios 2 and 3, and SC-007.
#[test]
fn without_the_grant_nothing_shows_that_the_plugin_is_installed() {
    let shop = shop();
    let only = counter("acme/stats");
    let with = site(&[("acme/shop", &shop), ("acme/stats", &only)]);
    let grants = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/stats\"]\n\
                  capabilities = [\"log\", \"observe-requests\"]\n";
    with.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let without = site(&[("acme/stats", &only)]);
    without.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let servers = [&with, &without].map(|site| Serving::start(site, &[]));
    assert_eq!(servers[0].report["extensions"]["endpoints"], json!([]));
    let targets = ["events.ics", "orders/1", "sync", "none", ""];
    let targets = targets.map(|path| format!("{SHOP}{path}"));
    for target in targets.iter().map(String::as_str).chain(["/about/", "/"]) {
        for method in ["GET", "HEAD", "POST", "PUT", "OPTIONS"] {
            let [with, without] = servers
                .each_ref()
                .map(|server| seen(&call(server.address, method, target, &[], b"")));
            assert_eq!(with, without, "{method} {target}");
            if target.starts_with(SHOP) {
                assert_eq!(with.0, 404, "{method} {target}");
            }
        }
    }
    // The log is read beside this, so the last lines of one may come after those of the other.
    let [with, without] = &servers;
    let told = |log: &str| crate::events::by_whom(log);
    let log = with.log_when(|log| told(log) == told(&without.log()));
    assert_eq!(told(&log), told(&without.log()));
}

/// Scenario 4 and SC-006: whatever else a site has, what is below `/_whisper/` is the server's.
#[test]
fn nothing_else_answers_at_the_address_of_an_endpoint() {
    let away = r#"{"redirect":"/about/"}"#;
    let notice = insert("body-end", r#""html":"<p>Taken</p>""#);
    let (detours, inserts) = (
        proposer("acme/detours", &[(RequestReceived, away)]),
        proposer("acme/inserts", &[(RequestReceived, &notice)]),
    );
    // Another plugin has the same paths, at addresses of its own.
    let other = plugin("acme/shop-2", &tables(), &[TOLD; 3]);
    let site = site(&[
        ("acme/detours", &detours),
        ("acme/inserts", &inserts),
        ("acme/shop", &shop()),
        ("acme/shop-2", &other),
    ]);
    let server = Serving::start(&site, &[]);
    for id in ["acme/shop", "acme/shop-2"] {
        let path = format!("/_whisper/plugins/{id}/events.ics");
        let reply = server.get(&path);
        assert_eq!(reply.status, 200, "{}", server.log());
        let told: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(told["path"], path);
    }
    let reply = server.get(&format!("{SHOP}none"));
    assert_eq!(reply.status, 404);
    assert!(!reply.text().contains("Taken"), "{}", reply.text());
    drop(server);
    // A redirect of the site cannot begin there.
    site.forget_served();
    let toml = crate::themes::configuration(Some(crate::themes::THEME));
    let toml = toml.replace("\"/old/\"", &format!("\"{SHOP}events.ics\""));
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    crate::site_repository::assert_status(&site.pull(&[]), 0);
    let output = whisper(&site, &["serve", "--listen", "127.0.0.1:0"], &[])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(errors.contains("reserved-address"), "{errors}");
}

/// FR-024: a test of an endpoint tells its author why a request was refused, which no caller learns, and
/// never a secret.
#[test]
fn a_test_says_why_a_call_was_refused() {
    let shops = Shop::new();
    let folder = shops.offer("shop", &shop());
    let text = "format = 1\n[[test]]\nname = \"an order\"\nmoment = 2026-12-23T10:00:00Z\n\
                secrets = { signing = \"made-up-for-this\" }\n\
                [[test.step]]\ncall = \"/orders/17\"\nmethod = \"POST\"\nexpect = { status = 200 }\n\
                [[test.step]]\ncall = \"/orders/17\"\nmethod = \"POST\"\nmessage = \"paid\"\n\
                sign = \"signing\"\nexpect = { status = 200, type = \"application/json\" }\n";
    let project = tests_project(&shops, "calls", &[("calls.toml", text)]);
    let project = arg(&project);
    let args = [&*project, "--package", &*folder];
    let shown = shops.tested(&args, 1);
    let expected = "step 1 (POST /orders/17) status: expected 200, found 401\n        \
                    step 1 (POST /orders/17) reason: the request has no proof\n1 test, 1 failed\n";
    assert!(shown.ends_with(expected), "{shown}");
    let report = test_report(&shops, &args, 1);
    let steps = &report["files"][0]["tests"][0]["steps"];
    assert_eq!(steps[0]["reply"]["status"], 401);
    assert_eq!(steps[1]["reply"]["status"], 200);
    assert_eq!(steps[1]["call"], "/orders/17");
    assert!(!report.to_string().contains("made-up-for-this"));

    let text = "format = 1\n[[test]]\nname = \"none\"\nmoment = 2026-12-23T10:00:00Z\n\
                [[test.step]]\ncall = \"/sync\"\nmethod = \"POST\"\nmessage_file = \"none\"\n";
    let project = tests_project(&shops, "broken", &[("calls.toml", text)]);
    let (_, errors) = shops.run(&["test", &arg(&project), "--package", &*folder], 65);
    assert!(
        errors.contains("8:16: `message_file` cannot be read"),
        "{errors}"
    );
}
