//! Another host for a server that encrypts comes into force only with a certificate for it
//! (specs/040-blue-green-swaps US2; FR-007, research R10).

use std::net::SocketAddr;
use std::thread;
use std::time::{Duration, Instant};

use testkit::certificates::TestAuthority;

use crate::living::{Way, bring, failed, field, living, swapped};
use crate::serve_automatic::Scene;
use crate::serve_https::{BASE, OWN, site_at, visit};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};

const HEALTH: &str = "/_whisper/health";

/// The configuration of the site at `base` with this `title`.
fn at(base: &str, title: &str) -> String {
    let toml = site_toml(ONE).replace("http://localhost:8080/", base);
    toml.replace("Pulled", title)
}

/// Brings the configuration of the site at `base` with this `title` to the server.
fn move_to(site: &Site, base: &str, title: &str) -> String {
    let toml = at(base, title);
    bring(site, Way::GitPull, &[("site.toml", toml.as_bytes())])
}

/// Whether a visitor who trusts `authority` gets the site as `host`, with this `title`.
fn shows(address: SocketAddr, authority: &TestAuthority, host: &str, title: &str) -> bool {
    visit(address, authority, host, "/")
        .is_ok_and(|reply| reply.status == 200 && reply.text().contains(title))
}

#[test]
fn another_host_waits_for_ones_own_certificate() {
    let authority = TestAuthority::new().unwrap();
    let site = site_at(BASE);
    site.server_settings(OWN);
    let only = |names: &[&str]| site.certificate("site", &authority.valid(names).unwrap());
    only(&["example.com"]);
    let server = living(&site);
    let shown =
        |server: &Serving, host: &str, title: &str| shows(server.address, &authority, host, title);
    // The rest of the configuration needs no other certificate.
    let commit = move_to(&site, BASE, "Second");
    swapped(&server, &commit);
    assert!(shown(&server, "example.com", "Second"));

    // An address that would lead visitors to the unencrypted one is a mistake of the commit.
    let commit = move_to(&site, "http://example.com/", "Plain");
    let line = failed(&server, &commit);
    assert_eq!(field(&line, "step"), "certificate", "{line}");
    assert!(line.contains("change it to `https://`"), "{line}");
    assert!(shown(&server, "example.com", "Second"));

    let commit = move_to(&site, "https://example.org/", "Third");
    let line = failed(&server, &commit);
    assert_eq!(field(&line, "step"), "certificate", "{line}");
    assert!(line.contains("not for `example.org`"), "{line}");
    assert!(shown(&server, "example.com", "Second"));
    // A start does not take the site away either.
    server.stop();
    let server = living(&site);
    let held = &server.report["held_back"];
    assert_eq!(held["step"], "certificate", "{held}");
    assert_eq!(held["commit"], commit.as_str());
    assert!(shown(&server, "example.com", "Second"));
    server.stop();

    // With a certificate for both, either host is served, and changed to at once.
    only(&["example.com", "example.org"]);
    let server = living(&site);
    assert_eq!(server.report["commit"], commit.as_str());
    assert!(shown(&server, "example.org", "Third"));
    let commit = move_to(&site, BASE, "Fourth");
    swapped(&server, &commit);
    assert!(shown(&server, "example.com", "Fourth"));
    assert!(!shown(&server, "example.org", "Fourth"));
    // The next certificate need not be for the host that the site had at the start.
    let next = TestAuthority::new().unwrap();
    site.certificate("site", &next.valid(&["example.com"]).unwrap());
    let began = Instant::now();
    while !shows(server.address, &next, "example.com", "Fourth") {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "{}",
            server.log()
        );
        thread::sleep(Duration::from_millis(100));
    }
    server.stop();
}

/// One that the server obtains is for the names of the start alone, and a new start obtains another.
#[test]
fn another_host_waits_for_a_start_with_an_automatic_certificate() {
    let scene = Scene::new();
    let start = || {
        let listen = scene.listen.to_string();
        Serving::at(&scene.site, &listen, &["--log", "info", "--minute", "200"])
    };
    let shown =
        |host: &str, title: &str| shows(scene.listen, scene.authority.issuer(), host, title);
    let server = start();
    assert!(shown("example.com", "Pulled"));
    let commit = move_to(&scene.site, BASE, "Second");
    swapped(&server, &commit);
    assert!(shown("example.com", "Second"));
    let commit = move_to(&scene.site, "https://example.org/", "Third");
    let line = failed(&server, &commit);
    assert_eq!(field(&line, "step"), "certificate", "{line}");
    assert!(line.contains("start the server again"), "{line}");
    assert!(shown("example.com", "Second"));
    assert_eq!(scene.authority.ordered().len(), 1);
    server.stop();
    scene.authority.lead("example.org", scene.listen, None);
    let server = start();
    assert_eq!(server.report["commit"], commit.as_str());
    assert!(shown("example.org", "Third"));
    server.stop();
}

/// Whoever encrypts for the server has the certificate, so nothing waits.
#[test]
fn a_server_behind_a_proxy_takes_another_host() {
    let site = site_at(BASE);
    site.server_settings("behind_proxy = true\n");
    let server = living(&site);
    let commit = move_to(&site, "https://example.org/", "Second");
    swapped(&server, &commit);
    let page = server.get(HEALTH);
    assert_eq!(page.status, 200);
    server.stop();
}
