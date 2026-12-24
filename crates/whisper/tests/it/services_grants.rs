//! Process tests of what an administrator is told of services, and decides
//! (specs/028-outbound-network US2).

use serde_json::{Value, json};
use testkit::packages::Package;
use testkit::packages::services::Calling;
use testkit::service::Answering;

use crate::extensions::{Shop, acme};
use crate::proposals::site;
use crate::serve::follows_the_schema;
use crate::services::{SENT, declared, head, plugin, received, service, unsigned};
use crate::serving::{Serving, whisper};
use crate::site_repository::Site;

const SECRET: &str = "plugin.acme.shop.mail";
const TELLS: &str = "  it can send what it learns of visitors to these services\n";

/// A shop with a service for each way to send a key, and one without.
fn tables() -> String {
    [
        declared(
            "api.mail.example",
            "description = \"Sends mail.\"\nkey = { bearer = \"mail\" }",
        ),
        declared(
            "pay.example:8443",
            "key = { header = \"X-Api-Key\", secret = \"mail\" }",
        ),
        declared(
            "printer:631",
            "key = { user = \"shop\", secret = \"mail\" }",
        ),
        declared("spam.example", ""),
    ]
    .concat()
}

fn shop() -> Package {
    let calling = Calling {
        at_events: &[(SENT, &[])],
        ..Calling::default()
    };
    unsigned("acme/shop", &tables(), &calling)
}

/// What a report for people has of [`shop`]: `granted` follows each service, and `state` each key.
fn lines(granted: [&str; 4], state: &str) -> String {
    let [mail, pay, printer, spam] = granted;
    format!(
        "  api.mail.example\n    Sends mail.\n    \
             gets the secret `{SECRET}` as a bearer token{state}\n{mail}  \
           pay.example:8443\n    gets the secret `{SECRET}` in the header `x-api-key`\n{pay}  \
           printer:631\n    gets the secret `{SECRET}` as the password of `shop`\n{printer}  \
           spam.example\n{spam}"
    )
}

/// The line for a service that `grant` would permit.
fn refused(grant: &str) -> String {
    format!(
        "    not granted, so calls are refused; {grant} in `services` of `[grants.\"acme/shop\"]` \
         grants it\n"
    )
}

/// What a report knows of the grants of [`shop`].
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// No site is named.
    Nothing,
    /// The site grants none.
    NoGrant,
    /// The site grants the first, internal and without encryption.
    First,
}

/// The same as JSON has it.
fn described(known: Known) -> Value {
    let service = |host: &str, meaning: Option<&str>, key: Option<(&str, &str, Option<&str>)>| {
        let grant = known == Known::First && host == "api.mail.example";
        let of_grant = |value: bool| grant.then_some(value);
        json!({
            "host": host,
            "description": meaning,
            "key": key.map(|(form, header, user)| json!({
                "form": form, "header": header, "user": user, "secret": SECRET,
            })),
            "waits": false,
            "granted": (known != Known::Nothing).then_some(grant),
            "internal": of_grant(true),
            "encrypted": of_grant(false),
            "wait_granted": of_grant(false),
        })
    };
    let bearer = Some(("bearer", "authorization", None));
    json!([
        service("api.mail.example", Some("Sends mail."), bearer),
        service(
            "pay.example:8443",
            None,
            Some(("header", "x-api-key", None))
        ),
        service(
            "printer:631",
            None,
            Some(("user", "authorization", Some("shop")))
        ),
        service("spam.example", None, None),
    ])
}

/// Puts `services` as the grant of `acme/shop` in the policy of `site`.
fn grant(site: &Site, services: &str) {
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
         capabilities = [\"call-services\", \"log\", \"observe-requests\"]\nservices = [{services}]\n"
    );
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
}

/// Scenarios 1 and 5.
#[test]
fn a_report_lists_every_service_with_its_key_and_grant() {
    let shops = Shop::new();
    let folder = shops.offer("shop", &shop().signed(&acme()).unwrap());
    let (report, _) = shops.run(&["validate", &folder], 0);
    let expected = format!("services\n{}{TELLS}", lines([""; 4], ""));
    assert!(report.ends_with(&expected), "{report}");
    let report = shops.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["services"], described(Known::Nothing));
    assert_eq!(report["extension"]["tells_of_visitors"], json!(true));

    // The site grants nothing yet, and the lines that would are there.
    let grants = [
        "\"api.mail.example\"",
        "\"pay.example:8443\"",
        "{ host = \"printer:631\", internal = true }",
        "\"spam.example\"",
    ];
    let none = grants.map(refused);
    let expected = format!(
        "services\n{}{TELLS}",
        lines(none.each_ref().map(String::as_str), "")
    );
    let all = format!("services = [{}]", grants.join(", "));
    for command in ["validate", "install"] {
        let args = [command, &folder, "--site", "site/repository"];
        let (report, _) = shops.run(&args, 0);
        assert!(report.ends_with(&expected), "{report}");
        assert!(report.contains(&all), "{report}");
        let report = shops.report(&args, 0);
        assert_eq!(report["extension"]["services"], described(Known::NoGrant));
    }
    let report = shops.report(&["install", &folder, "--site", "site/repository"], 0);
    assert_eq!(report["service_changes"], json!([]));
}

/// A plugin that learns of nobody has no such line.
#[test]
fn a_plugin_that_learns_of_no_visitor_is_not_said_to_tell_of_them() {
    let shops = Shop::new();
    let quiet = plugin("acme/shop", &declared("a.example", ""), &Calling::default());
    let folder = shops.offer("shop", &quiet);
    let (report, _) = shops.run(&["validate", &folder], 0);
    assert!(report.ends_with("services\n  a.example\n"), "{report}");
    let report = shops.report(&["validate", &folder], 0);
    assert_eq!(report["extension"]["tells_of_visitors"], json!(false));
}

/// A new version cannot begin to talk to somebody else unnoticed.
#[test]
fn an_install_tells_how_the_services_changed() {
    let shops = Shop::new();
    let site = ["--site", "site/repository"];
    let folder = shops.offer("shop", &shop().signed(&acme()).unwrap());
    shops.run(&[&["install", &folder], &site[..]].concat(), 0);
    let tables = [
        declared("api.mail.example", "description = \"Sends more mail.\""),
        declared("other.example", ""),
        declared("spam.example", ""),
    ];
    let calling = Calling {
        at_events: &[(SENT, &[])],
        ..Calling::default()
    };
    let new = unsigned("acme/shop", &tables.concat(), &calling)
        .manifest_with("version = \"1.0.0\"", "version = \"1.1.0\"")
        .signed(&acme())
        .unwrap();
    let folder = shops.offer("new", &new);
    let install = [&["install", &folder, "--replace"], &site[..]].concat();
    let (report, _) = shops.run(&install, 0);
    let expected = "changed services\n  api.mail.example  changed\n  other.example  added\n  \
                    pay.example:8443  removed\n  printer:631  removed\n";
    assert!(report.ends_with(expected), "{report}");
}

/// A server says at its start what is granted.
#[test]
fn a_server_lists_the_services() {
    let site = site(&[("acme/shop", &shop().signed(&acme()).unwrap())]);
    grant(
        &site,
        "{ host = \"api.mail.example\", internal = true, encrypted = false }",
    );
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let mut expected = described(Known::First);
    for one in expected.as_array_mut().unwrap() {
        one["extension"] = json!("acme/shop");
        one["available"] = json!(false);
    }
    assert_eq!(server.report["extensions"]["services"], expected);
    // One that cannot listen ends by itself, and has told the same.
    drop(server);
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = taken.local_addr().unwrap().to_string();
    let args = ["serve", "--listen", &listen];
    let output = whisper(&site, &args, &[]).output().unwrap();
    assert!(!output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    let granted = "    granted, also in the own network, not encrypted\n";
    let others = [
        "\"pay.example:8443\"",
        "{ host = \"printer:631\", internal = true }",
        "\"spam.example\"",
    ];
    let [pay, printer, spam] = others.map(refused);
    let expected = lines([granted, &pay, &printer, &spam], ", which is not there");
    let expected = format!("services    acme/shop\n{expected}");
    assert!(said.contains(&expected), "{said}");
}

/// Scenario 2: of three services, one is granted, one is only declared, and one is neither.
#[test]
fn only_what_is_granted_is_called() {
    let (mail, granted) = service(vec![Answering::Echo]);
    let (other, declared_only) = service(vec![Answering::Echo]);
    let (third, unknown) = service(vec![Answering::Echo]);
    let heads = [&unknown, &declared_only, &granted].map(|host| head(host, "GET", "/", ""));
    let calls = heads.each_ref().map(|head| (head.as_str(), &b""[..]));
    let calling = Calling {
        at_events: &[(SENT, &calls)],
        ..Calling::default()
    };
    let tables = [declared(&granted, ""), declared(&declared_only, "")].concat();
    let shop = plugin("acme/shop", &tables, &calling);
    let site = site(&[("acme/shop", &shop)]);
    let one = format!("{{ host = \"{granted}\", internal = true, encrypted = false }}");
    grant(&site, &one);
    let server = Serving::start(&site, &[]);
    for _ in 0..3 {
        assert_eq!(server.get("/about/").status, 200);
    }
    assert_eq!(received(&mail, 3).len(), 3, "{}", server.log());
    assert_eq!((other.connections(), third.connections()), (0, 0));
    // Once in this minute for this reason, whatever the plugin tries, with the first host.
    let log = server.log_with(&[&unknown]);
    let said = log.lines();
    let said: Vec<_> = said
        .filter(|line| line.contains("reason=\"service\""))
        .collect();
    assert!(matches!(said[..], [one] if one.contains(&unknown)), "{log}");
}

/// Scenario 3: the name of this machine leads to an address of its own, or nowhere on Windows, where the
/// call is tried three times before its plugin is told.
#[test]
fn an_internal_address_needs_a_grant_that_says_so() {
    let (mail, address) = service(vec![Answering::Echo]);
    let port = address.rsplit(':').next().unwrap();
    // A name with a dot that other systems lead to this machine.
    let host = format!("shop.localhost:{port}");
    let head = head(&host, "GET", "/", "");
    let calling = Calling {
        at_events: &[(SENT, &[(&head, b"")])],
        ..Calling::default()
    };
    let shop = plugin("acme/shop", &declared(&host, ""), &calling);
    let site = site(&[("acme/shop", &shop)]);
    grant(&site, &format!("\"{host}\""));
    let server = Serving::start(&site, &[]);
    let _ = server.get("/about/");
    let told = "\\\"failure\\\":\\\"";
    let mut logs = (0..5).map(|_| server.log_with(&[told]));
    let log = logs.find(|log| log.contains(told));
    let log = log.unwrap_or_else(|| server.log());
    let is = |kind| log.contains(&format!("{told}{kind}"));
    assert!(
        is("not-permitted") || cfg!(windows) && is("not-found"),
        "{log}"
    );
    assert_eq!(mail.connections(), 0, "{log}");
}

/// Scenario 4.
#[test]
fn a_redirect_is_the_answer_and_is_not_followed() {
    let (away, elsewhere) = service(vec![Answering::Echo]);
    let more = format!("Location: http://{elsewhere}/taken\r\n");
    let (mail, host) = service(vec![Answering::with("302 Found", &more, b"")]);
    let head = head(&host, "GET", "/", "");
    let calling = Calling {
        at_events: &[(SENT, &[(&head, b"")])],
        ..Calling::default()
    };
    let tables = [declared(&host, ""), declared(&elsewhere, "")].concat();
    let shop = plugin("acme/shop", &tables, &calling);
    let server = Serving::start(&site(&[("acme/shop", &shop)]), &[]);
    let _ = server.get("/about/");
    let log = server.log_with(&["\\\"status\\\":302"]);
    assert!(
        log.contains("\\\"status\\\":302") && log.contains("/taken"),
        "{log}"
    );
    assert_eq!((mail.connections(), away.connections()), (1, 0));
}
