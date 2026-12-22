//! Process tests of the ingress settings of `whisper serve` (specs/019-ingress-controller, User
//! Stories 2 to 4, SC-007).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use testkit::http::{Reply, ask};

use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// A site whose `site.toml` has `settings` too.
fn site(settings: &str) -> Site {
    Site::new(&format!("{ONE}\n{settings}"))
}

const TWO_EACH: &str = "[rate_limit]\nrequests_per_minute = 1\nburst = 2\n";

impl Serving {
    fn asked(&self, headers: &[&str]) -> Reply {
        ask(self.address, "GET", "/", headers).unwrap()
    }

    /// The statuses of three requests with `headers`.
    fn three(&self, headers: &[&str]) -> [u16; 3] {
        [(); 3].map(|()| self.asked(headers).status)
    }
}

const FIRST: &str = "X-Forwarded-For: 192.0.2.1";
const SECOND: &str = "X-Forwarded-For: 192.0.2.2";

#[test]
fn visitors_behind_a_proxy_on_this_machine_are_limited_each_without_any_setting() {
    let site = site(TWO_EACH);
    let server = Serving::start(&site, &[]);
    let found = server.asked(&[FIRST]).status;
    assert_ne!(found, 429);
    assert_eq!(server.three(&[FIRST]), [found, 429, 429]);
    assert_eq!(server.three(&[SECOND]), [found, found, 429]);
}

#[test]
fn a_site_without_settings_has_the_usual_limit() {
    let site = site("");
    let server = Serving::start(&site, &[]);
    // As fast as one after another is, the burst is used up after 600 and what refills meanwhile. A
    // file that is not there is answered fastest, so little refills even on a busy machine.
    let status = || ask(server.address, "GET", "/media/none", &[FIRST]).unwrap();
    let refused = (0..20_000).position(|_| status().status == 429);
    assert!(refused.unwrap() >= 600, "{refused:?}");
}

#[test]
fn whom_the_settings_do_not_trust_is_one_visitor() {
    let site = site(TWO_EACH);
    let origin = site.origin.display().to_string();
    site.settings(&origin, "[server]\ntrusted_proxies = []\n");
    let server = Serving::start(&site, &[]);
    let found = server.asked(&[FIRST]).status;
    assert_eq!(server.three(&[SECOND]), [found, 429, 429]);
}

#[test]
fn a_site_permits_another_website_to_read_it() {
    let site = site("[[cors]]\npath = \"/media/\"\norigins = [\"https://app.example.com\"]\n");
    let server = Serving::start(&site, &[]);
    let permitted = |target| {
        let origin = "Origin: https://app.example.com";
        let reply = ask(server.address, "GET", target, &[origin]).unwrap();
        let header = reply.header("access-control-allow-origin");
        header.map(str::to_owned)
    };
    assert_eq!(
        permitted("/media/a.jpg").as_deref(),
        Some("https://app.example.com")
    );
    assert_eq!(permitted("/"), None);
}

#[test]
fn a_server_does_not_start_with_an_invalid_setting() {
    let site = site("[rate_limit]\nburst = 0\n");
    let output = site.whisper(&["serve", "--listen", "127.0.0.1:0"], &[], None);
    assert_status(&output, 78);
    let errors = text(&output.stderr);
    assert!(
        errors.contains("site.toml:") && errors.contains("`rate_limit.burst` must be from 1"),
        "{errors}"
    );
    let site = self::site("");
    let origin = site.origin.display().to_string();
    site.settings(&origin, "[server]\ntrusted_proxies = [\"proxy\"]\n");
    let output = site.whisper(&["serve", "--listen", "127.0.0.1:0"], &[], None);
    assert_status(&output, 78);
    let errors = text(&output.stderr);
    assert!(errors.contains("`server.trusted_proxies`"), "{errors}");
}
