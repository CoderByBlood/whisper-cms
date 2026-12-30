//! Process tests of a server that reaches others through a proxy (specs/028-outbound-network US8, FR-034,
//! FR-035).

use serde_json::json;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use testkit::certificates::TestAuthority;
use testkit::packages::services::Calling;
use testkit::proxy::{Proxying, TestProxy};
use testkit::service::{Answering, TestService};

use crate::callers::store;
use crate::proposals::site;
use crate::serve::follows_the_schema;
use crate::serve_automatic::Scene;
use crate::services::{SENT, declared, head, plugin, received, service};
use crate::serving::{Serving, whisper};
use crate::site_repository::{KEY, Site};
use crate::terminal::Terminal;

const NAME: &str = "api.mail.example";
const PASSWORD: &str = "outbound.proxy.password";
const SERVE: [&str; 5] = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];

/// A site whose plugin calls [`NAME`] and the service at `internal` when a page was sent.
fn calls_both(internal: &str) -> Site {
    // Windows looks on the internet for an authority that it does not know, for up to ten seconds, which is as long as
    // a call may take that does not say how long.
    let heads = [NAME, internal].map(|host| head(host, "GET", "/", r#""seconds":30"#));
    let calls = heads.each_ref().map(|head| (head.as_str(), &b""[..]));
    let calling = Calling {
        at_events: &[(SENT, &calls)],
        ..Calling::default()
    };
    let tables = declared(NAME, "") + &declared(internal, "");
    let shop = plugin("acme/shop", &tables, &calling);
    let site = site(&[("acme/shop", &shop)]);
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
         capabilities = [\"call-services\", \"log\", \"observe-requests\"]\n\
         services = [\"{NAME}\", {{ host = \"{internal}\", internal = true, encrypted = false }}]\n"
    );
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    site
}

/// Names the proxy at `proxy` in the settings of `site`, with `more`.
fn through(site: &Site, proxy: &TestProxy, more: &str) {
    let address = proxy.address();
    site.server_settings(&format!(
        "\n[outbound]\nproxy = \"http://{address}\"\n{more}"
    ));
}

/// The setting and its user: the call goes through the proxy, which leads to a service that this machine does
/// not trust, so that nothing is sent. What the site calls internal is reached directly.
#[test]
fn calls_go_through_the_proxy_of_the_settings_and_internal_ones_around_it() {
    let (printer, internal) = service(vec![Answering::Echo]);
    let site = calls_both(&internal);
    let pair = TestAuthority::new().unwrap().valid(&[NAME]).unwrap();
    let mail = TestService::start([Answering::Echo], Some(&pair)).unwrap();
    let proxy = TestProxy::start(None).unwrap();
    proxy.lead(&format!("{NAME}:443"), mail.address());
    proxy.ask_for("whisper", "open-sesame-73912");
    through(&site, &proxy, "proxy_user = \"whisper\"\n");
    store(&site, PASSWORD, "production", "open-sesame-73912");
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let host = proxy.address().to_string();
    let expected = json!({ "host": host, "from": "outbound.proxy", "usable": true });
    assert_eq!(server.report["proxy"], expected);
    assert_eq!(server.get("/about/").status, 200);
    // The plugin is told after the call was repeated twice, 12 seconds later.
    let log = server.log_after_repeats(&["bad-certificate"]);
    assert!(log.contains("bad-certificate"), "{log}");
    assert_eq!(received(&printer, 1).len(), 1);
    assert_eq!(mail.received().len(), 0);
    let asked = proxy.asked();
    assert!(asked.contains(&format!("{NAME}:443")), "{asked:?}");
    assert!(!asked.contains(&internal), "{asked:?}");
    let told = format!("{log}{}", server.report);
    assert!(!told.contains("open-sesame"), "{told}");
}

#[test]
fn a_proxy_that_refuses_ends_calls_and_the_log_says_why() {
    let (_printer, internal) = service(vec![Answering::Echo]);
    let site = calls_both(&internal);
    let proxy = TestProxy::start(None).unwrap();
    proxy.change(Proxying::Refuse("403 Forbidden"));
    let address = format!("http://whisper:open-sesame@{}", proxy.address());
    let env = [("HTTPS_PROXY", address.as_str())];
    let server = Serving::running(whisper(&site, &SERVE, &env));
    follows_the_schema(&server.report);
    assert_eq!(server.report["proxy"]["from"], "HTTPS_PROXY");
    let _ = server.get("/about/");
    let refuses = "it refuses with the status 403 Forbidden";
    let log = server.log_with(&[refuses]);
    for part in [refuses, &proxy.address().to_string()] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    assert!(!log.contains("open-sesame"), "{log}");
}

/// What cannot be used is told at the start, and nothing goes around it.
#[test]
fn a_proxy_that_cannot_be_used_is_told_at_the_start() {
    let (_printer, internal) = service(vec![Answering::Echo]);
    let site = calls_both(&internal);
    let env = [("ALL_PROXY", "socks5://me:open-sesame@proxy.example:1080")];
    let server = Serving::running(whisper(&site, &SERVE, &env));
    follows_the_schema(&server.report);
    let expected = json!({ "host": null, "from": "ALL_PROXY", "usable": false });
    assert_eq!(server.report["proxy"], expected);
    let _ = server.get("/about/");
    let unusable = "its address or password cannot be used";
    let log = server.log_with(&["correct `ALL_PROXY`", unusable]);
    for part in ["correct `ALL_PROXY`", unusable] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    assert!(!log.contains("open-sesame"), "{log}");
    drop(server);

    // A password that nobody stored.
    let proxy = TestProxy::start(None).unwrap();
    through(&site, &proxy, "proxy_user = \"whisper\"\n");
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["proxy"]["usable"], false);
    let _ = server.get("/about/");
    let set = "whisper secret set outbound.proxy.password --environment production";
    let log = server.log_with(&[set, unusable]);
    assert!(log.contains(set) && log.contains(unusable), "{log}");
    assert_eq!(proxy.asked().len(), 0);
}

/// `none` wins over the variables, and a server that calls nobody names no proxy.
#[test]
fn a_server_without_a_proxy_says_so() {
    let (_printer, internal) = service(vec![Answering::Echo]);
    let calling = calls_both(&internal);
    calling.server_settings("\n[outbound]\nproxy = \"none\"\n");
    let quiet = site(&[]);
    for site in [&calling, &quiet] {
        let env = [("HTTPS_PROXY", "http://proxy.example:3128")];
        let server = Serving::running(whisper(site, &SERVE, &env));
        follows_the_schema(&server.report);
        assert_eq!(server.report["proxy"], json!(null));
    }
}

/// People see which proxy is used, and certificates are obtained through it (FR-035).
#[test]
fn a_certificate_is_obtained_and_renewed_through_the_proxy() {
    let scene = Scene::new();
    let proxy = TestProxy::start(None).unwrap();
    let address = proxy.address();
    scene.settings(&format!("\n[outbound]\nproxy = \"http://{address}\"\n"));
    let server = scene.start();
    assert_eq!(server.report["certificate"]["names"][0], "example.com");
    assert_eq!(server.report["proxy"]["host"], address.to_string());
    let directory = scene.authority.address();
    let asked = proxy.asked();
    assert_ne!(asked.len(), 0);
    for one in asked {
        assert!(directory.contains(&one), "{one}");
    }
    drop(server);
    let listen = scene.listen.to_string();
    let mut terminal = crate::serve_https::terminal(&scene.site, &["--listen", &listen]);
    let shown = terminal.wait_for("fingerprint sha256:");
    let line = format!("proxy       {address}, from `outbound.proxy`");
    assert!(shown.contains(&line), "{shown}");
    terminal.type_keys("\u{3}");
    assert!(terminal.finish().0);

    // The authority advises to renew at once (SC-010).
    let ago = |hours| Timestamp::now() - SignedDuration::from_hours(hours);
    scene.authority.advise(Some((ago(2), ago(1))));
    let before = proxy.asked().len();
    let server = scene.start();
    // The server looks again after 30 seconds.
    let until = Instant::now() + Duration::from_secs(60);
    while scene.authority.ordered().len() < 2 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    let ordered = scene.authority.ordered();
    assert_eq!(ordered.len(), 2);
    assert!(ordered[1].replaces.is_some());
    assert!(proxy.asked().len() > before);
    drop(server);
}

/// What the operator sees in a terminal: a proxy that cannot be used, and a key that cannot be sent.
#[test]
fn an_operator_is_told_what_to_correct() {
    let tables = declared("pay.example", "wait = true\nkey = { bearer = \"pay\" }\n");
    let shop = plugin("acme/shop", &tables, &Calling::default());
    let site = site(&[("acme/shop", &shop)]);
    let grants = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/shop\"]\n\
                  capabilities = [\"call-services\"]\nservices = [\"pay.example\"]\n";
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    store(&site, "plugin.acme.shop.pay", "production", "short");
    let home = site.work.join("home").display().to_string();
    let args = [
        "serve",
        "--settings",
        "settings.toml",
        "--listen",
        "127.0.0.1:0",
    ];
    let shown = |more: &[(&str, &str)]| {
        let mut env = vec![("HOME", home.as_str()), ("WHISPER_SECRETS_KEY", KEY)];
        env.extend(more);
        let mut terminal = Terminal::run(&site.work, &args, &env);
        terminal.wait_for("fingerprint sha256:");
        terminal.type_keys("\u{3}");
        let (succeeded, shown) = terminal.finish();
        assert!(succeeded, "{shown}");
        shown
    };
    let first = shown(&[("ALL_PROXY", "socks5://me:open-sesame@proxy.example:1080")]);
    site.server_settings("\n[outbound]\nproxy = \"http://127.0.0.1:9\"\nproxy_user = \"me\"\n");
    let second = shown(&[]);
    for (shown, parts) in [
        (
            &first,
            ["correct `ALL_PROXY`", "must have at least 8 bytes"],
        ),
        (
            &second,
            [
                "secret set outbound.proxy.password",
                "secret set plugin.acme.shop.pay",
            ],
        ),
    ] {
        for part in parts {
            assert!(shown.contains(part), "{part} is not in {shown}");
        }
        assert!(!shown.contains("open-sesame"), "{shown}");
        let grant = "    granted, but not to be waited for";
        assert!(shown.contains(grant), "no {grant} in {shown}");
    }
}
