//! Process tests of certificates that `whisper serve` obtains by itself, from a test authority
//! (specs/019-ingress-controller, User Story 7, SC-009, research R18 to R21).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fs;
use std::net::SocketAddr;

use adapter_secrets::{EnvironmentKey, FileSecretsStore};
use application::secrets::keep_certificate;
use domain::configuration::EnvironmentName;
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::acme::{AcmeServer, Fault};
use testkit::fakes::FakeMetrics;

use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serve_https::{BASE, free, site_at, terminal, visit};
use crate::serving::Serving;
use crate::site_repository::{KEY, Site, assert_status};

const HEALTH: &str = "/_whisper/health";

/// A site that will be served at `listen`, and the authority that gives it certificates.
pub struct Scene {
    pub site: Site,
    pub authority: AcmeServer,
    pub listen: SocketAddr,
}

impl Scene {
    pub fn new() -> Self {
        let scene = Self {
            site: site_at(BASE),
            authority: AcmeServer::start().unwrap(),
            listen: free("127.0.0.1"),
        };
        let root = scene.site.work.join("root.pem");
        fs::write(root, scene.authority.root()).unwrap();
        scene.settings("");
        scene.authority.lead("example.com", scene.listen, None);
        scene
    }

    /// Asks for a certificate, with more lines in the table.
    pub fn settings(&self, more: &str) {
        let directory = self.authority.address();
        self.site.server_settings(&format!(
            "[server.automatic_certificate]\naccept_terms = true\nauthority = \"{directory}\"\n\
             authority_root = \"root.pem\"\n{more}"
        ));
    }

    pub fn start(&self) -> Serving {
        Serving::at(&self.site, &self.listen.to_string(), &[])
    }

    fn visited(&self) -> bool {
        let issuer = self.authority.issuer();
        visit(self.listen, issuer, "example.com", HEALTH).is_ok_and(|reply| reply.status == 200)
    }
}

#[test]
fn a_local_site_is_served_over_https_after_three_settings_and_one_start() {
    let scene = Scene::new();
    // A working local site, with no more than `whisper init` writes.
    scene.site.server_settings("");
    let local = Serving::start(&scene.site, &[]);
    assert_eq!(local.report["way"], "same_machine");
    assert!(local.report["certificate"].is_null());
    follows_the_schema(&local.report);
    local.kill();

    // The base address (made by `site_at`), where to listen, and the terms; the rest is only to find
    // the test's authority instead of Let's Encrypt.
    scene.settings("contact = \"me@example.com\"\n");
    let server = scene.start();
    follows_the_schema(&server.report);
    assert_eq!(server.report["way"], "automatic_certificate");
    assert_eq!(server.report["url"], BASE);
    assert_eq!(server.report["certificate"]["names"][0], "example.com");
    assert!(scene.visited());
    server.kill();
    assert_eq!(scene.authority.ordered().len(), 1);
    assert_eq!(scene.authority.accounts(), [r#"["mailto:me@example.com"]"#]);

    // The next start needs no authority.
    let Scene { authority, .. } = &scene;
    authority.fail("/", Fault::Refuse(500, "serverInternal", "no"));
    let server = scene.start();
    assert!(scene.visited());
    server.kill();
    assert_eq!(authority.ordered().len(), 1);

    // The key and the account are in the store only, sealed, under a name the operator cannot set.
    let output = scene.site.whisper(&["secret", "list"], &[], None);
    assert!(text(&output.stdout).contains("tls.automatic"));
    let args = ["secret", "set", "tls.automatic"];
    let output = scene.site.whisper(&args, &[], Some(b"value"));
    assert_status(&output, 2);
}

#[test]
fn nothing_is_served_until_there_is_a_certificate_and_the_reason_is_told() {
    let scene = Scene::new();
    let denied = Fault::Refuse(403, "unauthorized", "not today");
    scene.authority.fail("/order", denied);
    let listen = scene.listen.to_string();
    let mut terminal = terminal(&scene.site, &["--listen", &listen]);
    terminal.wait_for(&format!(
        "waiting     for a certificate from {}",
        scene.authority.address()
    ));
    let shown = terminal.wait_for("not today");
    assert!(shown.contains("no certificate was obtained"), "{shown}");
    assert!(!shown.contains("serving"), "{shown}");
    assert!(!scene.visited());
    terminal.type_keys("\u{3}");
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
}

#[test]
fn a_stop_does_not_wait_for_the_authority() {
    let scene = Scene::new();
    let slow = Fault::Wait(std::time::Duration::from_secs(20));
    scene.authority.fail("/order", slow);
    let listen = scene.listen.to_string();
    let mut waiting = terminal(&scene.site, &["--listen", &listen]);
    waiting.wait_for("waiting");
    let started = std::time::Instant::now();
    while scene.authority.accounts().is_empty() {
        std::thread::yield_now();
    }
    waiting.type_keys("\u{3}");
    let (succeeded, shown) = waiting.finish();
    assert!(succeeded, "{shown}");
    assert!(started.elapsed().as_secs() < 15, "{:?}", started.elapsed());

    // An attempt that was cut off counts: the next start does not ask at once.
    scene.authority.mend();
    let mut again = terminal(&scene.site, &["--listen", &listen]);
    again.wait_for("waiting");
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(scene.authority.ordered().len(), 0);
    again.type_keys("\u{3}");
    assert!(again.finish().0);
}

#[test]
fn a_certificate_is_told_when_it_comes() {
    let scene = Scene::new();
    let listen = scene.listen.to_string();
    let mut terminal = terminal(&scene.site, &["--listen", &listen]);
    let shown = terminal.wait_for("fingerprint sha256:");
    assert!(shown.contains("certificate example.com, by "), "{shown}");
    assert!(
        shown.contains("serving     https://example.com/"),
        "{shown}"
    );
    assert!(scene.visited());
    terminal.type_keys("\u{3}");
    assert!(terminal.finish().0);
}

#[test]
fn programs_are_told_of_the_certificate_too() {
    let scene = Scene::new();
    let listen = scene.listen.to_string();
    let mut terminal = terminal(&scene.site, &["--listen", &listen, "--format", "json"]);
    let shown = terminal.wait_for("\"issuer\"");
    assert!(!shown.contains("waiting"), "{shown}");
    assert!(shown.contains("\"outcome\""), "{shown}");
    terminal.type_keys("\u{3}");
    assert!(terminal.finish().0);
}

#[test]
fn a_store_that_cannot_be_opened_stops_the_start() {
    let scene = Scene::new();
    let refused = |env: &[(&str, &str)], status: i32| {
        let args = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];
        let output = scene.site.whisper(&args, env, None);
        assert_status(&output, status);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        follows_the_schema(&report);
        assert_eq!(report["reason"], "secrets");
    };
    refused(&[("WHISPER_SECRETS_KEY", "")], 69);
    let server = scene.start();
    server.kill();
    let other = "cd".repeat(32);
    refused(&[("WHISPER_SECRETS_KEY", &other)], 77);

    // What a newer version of this program kept is not overwritten.
    let store = FileSecretsStore::new(&scene.site.work.join("site"));
    let keys = EnvironmentKey::from_variable(Some(KEY.to_owned()));
    let newer = SecretValue::new(b"what a newer version keeps".to_vec()).unwrap();
    let production = EnvironmentName::new("production").unwrap();
    let metrics = FakeMetrics::default();
    let now = Timestamp::now();
    keep_certificate(&store, &keys, &metrics, &production, newer, now).unwrap();
    refused(&[], 65);
}

/// A server that makes its key itself: the log says where, once, and the commands find it.
#[test]
fn a_server_makes_its_key_file_and_says_where() {
    let scene = Scene::new();
    let path = scene.site.work.join("settings.toml");
    let settings = fs::read_to_string(&path).unwrap();
    fs::write(&path, settings.replace("key = \"environment\"\n", "")).unwrap();
    let server = scene.start();
    let log = server.log_with(&["made the protection key"]);
    server.kill();
    let line = log
        .lines()
        .find(|line| line.contains("made the protection key"));
    assert!(line.unwrap().contains("keys"), "{log}");
    let output = scene.site.whisper(&["secret", "list"], &[], None);
    assert!(text(&output.stdout).contains("tls.automatic"));
    let server = scene.start();
    assert!(scene.visited());
    assert!(!server.log().contains("made the protection key"));
    server.kill();
}
