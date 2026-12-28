//! Process tests of the ways in which `whisper serve` reaches visitors, and of its own certificate
//! (specs/019-ingress-controller, User Story 6, SC-008, research R13 and R21).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test helpers: a failure fails the test"
)]

use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;

use domain::certificate::CertificatePair;
use jiff::{SignedDuration, Timestamp};
use rustls::ClientConfig;
use serde_json::Value;
use testkit::certificates::{ISSUER, KeyKind, TestAuthority};
use testkit::http::{Connection, Reply, ask, network_address};

use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{KEY, ONE, Site, assert_status, site_toml};
use crate::terminal::Terminal;

/// The address of the sites here.
pub const BASE: &str = "https://example.com/";

/// The settings of a certificate in `site.pem` and `site.key`.
pub const OWN: &str = "[server.certificate]\nchain = \"site.pem\"\nkey = \"site.key\"\n";

/// A site at `base`.
pub fn site_at(base: &str) -> Site {
    let site = Site::new(ONE);
    let toml = site_toml(ONE).replace("http://localhost:8080/", base);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    site
}

/// What a visitor who trusts `authority` gets for `target` over HTTPS.
pub fn visit(
    address: SocketAddr,
    authority: &TestAuthority,
    host: &str,
    target: &str,
) -> std::io::Result<Reply> {
    connect(address, &client(authority), host).and_then(|mut connection| {
        connection
            .send(&format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n"))
            .and_then(|()| connection.answer())
    })
}

fn client(authority: &TestAuthority) -> Arc<ClientConfig> {
    authority
        .client(rustls::ALL_VERSIONS, &["http/1.1"])
        .unwrap()
}

fn connect(
    address: SocketAddr,
    client: &Arc<ClientConfig>,
    host: &str,
) -> std::io::Result<Connection> {
    Connection::encrypted(address, host, client)
}

/// A certificate of `authority` for `names` from `begin` to `end`, in hours from now.
fn pair(authority: &TestAuthority, names: &[&str], (begin, end): (i64, i64)) -> CertificatePair {
    let at = |hours| Timestamp::now() + SignedDuration::from_hours(hours);
    authority
        .certificate(names, (at(begin), at(end)), KeyKind::Ecdsa)
        .unwrap()
}

/// A port of this machine that nobody uses, at `ip`.
pub fn free(ip: &str) -> SocketAddr {
    TcpListener::bind((ip, 0))
        .and_then(|listener| listener.local_addr())
        .unwrap()
}

/// `whisper serve` in a terminal, where it can be stopped as an operator does.
pub fn terminal(site: &Site, args: &[&str]) -> Terminal {
    let home = site.work.join("home").display().to_string();
    let mut all = vec!["serve", "--settings", "settings.toml"];
    all.extend(args);
    let env = [("HOME", home.as_str()), ("WHISPER_SECRETS_KEY", KEY)];
    Terminal::run(&site.work, &all, &env)
}

#[test]
fn a_site_with_its_own_certificate_is_served_over_https() {
    let authority = TestAuthority::new().unwrap();
    let site = site_at(BASE);
    let plain = free("127.0.0.1");
    let hosts = "additional_hosts = [\"www.example.com\"]";
    site.server_settings(&format!("http_listen = \"{plain}\"\n{hosts}\n{OWN}"));
    let names = ["example.com", "www.example.com"];
    site.certificate("site", &authority.valid(&names).unwrap());

    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    assert_eq!(server.report["url"], BASE);
    assert_eq!(server.report["way"], "own_certificate");
    let certificate = &server.report["certificate"];
    assert_eq!(certificate["names"], Value::from(names.to_vec()));
    assert_eq!(certificate["issuer"], format!("CN={ISSUER}"));
    let ends: Timestamp = certificate["ends"].as_str().unwrap().parse().unwrap();
    assert!(ends > Timestamp::now());

    let reply = visit(server.address, &authority, "example.com", "/nothing/").unwrap();
    assert_eq!(reply.status, 404);
    assert!(reply.header("strict-transport-security").is_some());
    // Another name of the site leads to the one it is known by, and so does plain HTTP.
    let to = |reply: &Reply| (reply.status, reply.header("location").map(str::to_owned));
    let expected = (301, Some(format!("{BASE}a?b")));
    let other = visit(server.address, &authority, "www.example.com", "/a?b").unwrap();
    assert_eq!(to(&other), expected);
    let from_plain = ask(plain, "GET", "/a?b", &[]).unwrap();
    assert_eq!(to(&from_plain), expected);
    server.kill();
}

#[test]
fn a_server_behind_a_proxy_listens_where_it_is_told() {
    let site = site_at(BASE);
    // An address that no machine has (RFC 5737).
    site.server_settings("listen = \"192.0.2.1:8080\"\nbehind_proxy = true\n");
    let output = site.whisper(&["serve", "--format", "json"], &[], None);
    assert_status(&output, 69);
    assert!(text(&output.stdout).contains("192.0.2.1:8080"));
}

#[test]
fn replaced_files_are_used_while_the_server_runs() {
    let first = TestAuthority::new().unwrap();
    let second = TestAuthority::new().unwrap();
    let site = site_at(BASE);
    let listen = free("127.0.0.1");
    site.server_settings(&format!("listen = \"{listen}\"\n{OWN}"));
    site.certificate("site", &first.valid(&["example.com"]).unwrap());
    let mut terminal = terminal(&site, &[]);
    let shown = terminal.wait_for("fingerprint sha256:");
    assert!(
        shown.contains(&format!("certificate example.com, by CN={ISSUER}, until 2")),
        "{shown}"
    );
    assert!(
        shown.contains("serving     https://example.com/"),
        "{shown}"
    );
    let health = "/_whisper/health";
    let trusts = |authority| visit(listen, authority, "example.com", health).is_ok();
    assert!(trusts(&first) && !trusts(&second));
    // One connection stays open all the time.
    let mut open = connect(listen, &client(&first), "example.com").unwrap();

    site.certificate("site", &second.valid(&["example.com"]).unwrap());
    let started = std::time::Instant::now();
    while !trusts(&second) {
        assert!(started.elapsed().as_secs() < 60, "FR-032");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(!trusts(&first));
    let request = format!("GET {health} HTTP/1.1\r\nHost: example.com\r\n\r\n");
    // It was idle longer than the server waits, or it is answered; either way it was not cut short.
    let answered = open.send(&request).and_then(|()| open.answer());
    assert!(answered.is_ok_and(|reply| reply.status == 200) || started.elapsed().as_secs() > 9);
    terminal.type_keys("\u{3}");
    let (succeeded, shown) = terminal.finish();
    assert!(succeeded, "{shown}");
}

/// Asserts that a server with `settings` does not start, for people and as JSON.
fn refused(site: &Site, settings: &str, reason: &str, said: &str) {
    site.server_settings(settings);
    let output = site.whisper(&["serve"], &[], None);
    assert_status(&output, 78);
    let errors = text(&output.stderr);
    assert!(errors.contains(said), "{errors}");
    assert!(!text(&output.stdout).contains("serving"));
    let output = site.whisper(&["serve", "--format", "json"], &[], None);
    assert_status(&output, 78);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    follows_the_schema(&report);
    assert_eq!(report["reason"], reason);
    assert_ne!(report["message"].as_str().unwrap(), "");
}

#[test]
fn a_certificate_that_cannot_be_used_stops_the_start() {
    let authority = TestAuthority::new().unwrap();
    let site = site_at(BASE);
    let own = format!("listen = \"127.0.0.1:0\"\n{OWN}");
    refused(&site, &own, "certificate_unreadable", "site.pem");

    site.certificate("site", &pair(&authority, &["example.org"], (-1, 24)));
    refused(&site, &own, "certificate_names", "not for `example.com`");
    site.certificate("site", &pair(&authority, &["example.com"], (-24, -1)));
    refused(&site, &own, "certificate_time", "ended at");
    site.certificate("site", &pair(&authority, &["example.com"], (1, 24)));
    refused(&site, &own, "certificate_time", "valid from");

    let good = pair(&authority, &["example.com"], (-1, 24));
    let other = pair(&authority, &["example.com"], (-1, 24));
    site.certificate("site", &good);
    fs::write(site.work.join("site.key"), other.key().expose()).unwrap();
    refused(&site, &own, "certificate_key", "does not belong");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let key = site.work.join("site.key");
        fs::set_permissions(&key, fs::Permissions::from_mode(0o640)).unwrap();
        refused(&site, &own, "key_file_exposed", "chmod 600");
    }
}

/// What comes of settings: whether the server listens for this machine only, names a certificate, and is
/// behind a proxy, and whether the base address is `https://` (contracts/configuration.md).
const COMBINATIONS: [([bool; 4], Result<&str, &str>); 16] = [
    ([true, false, false, false], Ok("same_machine")),
    ([true, false, false, true], Ok("same_machine")),
    ([true, false, true, false], Ok("same_machine")),
    ([true, false, true, true], Ok("same_machine")),
    ([true, true, false, false], Err("base_address_insecure")),
    ([true, true, false, true], Ok("own_certificate")),
    ([true, true, true, false], Err("base_address_insecure")),
    ([true, true, true, true], Err("proxy_and_certificate")),
    ([false, false, false, false], Err("unencrypted")),
    ([false, false, false, true], Err("unencrypted")),
    ([false, false, true, false], Err("base_address_insecure")),
    ([false, false, true, true], Ok("behind_proxy")),
    ([false, true, false, false], Err("base_address_insecure")),
    ([false, true, false, true], Ok("own_certificate")),
    ([false, true, true, false], Err("base_address_insecure")),
    ([false, true, true, true], Err("proxy_and_certificate")),
];

#[test]
fn no_combination_of_settings_serves_the_site_unencrypted_to_another_machine() {
    let authority = TestAuthority::new().unwrap();
    let sites = [site_at("http://example.com/"), site_at(BASE)];
    for site in &sites {
        site.certificate("site", &authority.valid(&["example.com"]).unwrap());
    }
    // Who comes from this machine's address in its network is another machine to the server.
    let network = network_address();
    if network.is_none() {
        eprintln!(
            "this machine has no network: only what does not start, and loopback, is checked"
        );
    }
    for ([loopback, certificate, proxy, encrypted_base], expected) in COMBINATIONS {
        let site = &sites[usize::from(encrypted_base)];
        let proxy = if proxy { "behind_proxy = true\n" } else { "" };
        let certificate = if certificate { OWN } else { "" };
        site.server_settings(&format!("{proxy}{certificate}"));
        let Some(ip) = loopback
            .then_some("127.0.0.1".parse().unwrap())
            .or_else(|| network.filter(|_| !loopback))
        else {
            continue;
        };
        let listen = SocketAddr::new(ip, 0).to_string();
        match expected {
            Err(reason) => {
                let args = ["serve", "--listen", &listen, "--format", "json"];
                let output = site.whisper(&args, &[], None);
                assert_status(&output, 78);
                let report: Value = serde_json::from_slice(&output.stdout).unwrap();
                assert_eq!(report["reason"], reason);
            }
            Ok(way) => {
                let server = Serving::at(site, &listen, &[]);
                follows_the_schema(&server.report);
                assert_eq!(server.report["way"], way);
                if let Some(ip) = network {
                    let address = SocketAddr::new(ip, server.address.port());
                    for target in ["/", "/_whisper/health"] {
                        let host = "X-Forwarded-For: 192.0.2.7";
                        let plain = ask(address, "GET", target, &[host]);
                        assert!(plain.is_err(), "{way}: {plain:?}");
                    }
                    let encrypted = visit(address, &authority, "example.com", "/");
                    assert_eq!(
                        encrypted.is_ok(),
                        way == "own_certificate" && !loopback,
                        "{way}"
                    );
                }
                if way != "own_certificate" && loopback {
                    assert_eq!(server.get("/_whisper/health").status, 200);
                }
                server.kill();
            }
        }
    }
}

#[test]
fn every_problem_is_told_at_once_and_whisper_validate_tells_them_too() {
    let site = site_at("http://example.com/");
    let settings = format!("listen = \"192.0.2.1:443\"\nbehind_proxy = true\n{OWN}");
    let said = "remove one of them";
    refused(&site, &settings, "base_address_insecure", said);
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, 78);
    let errors = text(&output.stderr);
    assert!(errors.contains("change it to `https://`"), "{errors}");
    assert!(errors.contains(said), "{errors}");
    assert!(errors.contains("2 problems in 2 files"), "{errors}");
    // The policy has nothing to do with it.
    let output = site.whisper(&["policy", "validate"], &[], None);
    assert_status(&output, 0);

    let others = "listen = \"192.0.2.1:8080\"\n";
    refused(
        &site,
        others,
        "unencrypted",
        "other machines can reach 192.0.2.1:8080",
    );
    let output = site.whisper(&["validate"], &[], None);
    assert!(text(&output.stderr).contains("other machines can reach"));
}

#[test]
fn the_documented_settings_are_valid_and_every_reason_is_explained() {
    let docs = include_str!("../../../../docs/guide/https.md");
    let site = site_at(BASE);
    assert_status(&site.pull(&[]), 0);
    let origin = site.origin.display().to_string();
    let mut examples = 0;
    for block in docs.split("```toml\n").skip(1) {
        let text: Vec<&str> = block.split("```").next().unwrap().lines().collect();
        let text: Vec<&str> = text.iter().map(|line| line.trim()).collect();
        let text = text.join("\n");
        if text.contains("[server") {
            site.settings(&origin, &text);
            let output = site.whisper(&["validate"], &[], None);
            assert_status(&output, 0);
            examples += 1;
        }
    }
    assert_eq!(examples, 4);
    for reason in [
        "unencrypted",
        "base_address_insecure",
        "proxy_and_certificate",
        "host_not_nameable",
        "no_effect",
        "same_port",
        "host_twice",
        "certificate_unreadable",
        "certificate_key",
        "certificate_names",
        "certificate_time",
        "key_file_exposed",
        "secrets",
    ] {
        assert!(docs.contains(&format!("\n| `{reason}` | ")), "{reason}");
    }
}
