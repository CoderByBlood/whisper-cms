//! A server that fetches when the host of its remote says that something was pushed (specs/039-live-content-updates US5;
//! FR-002 to FR-007, FR-035).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::Output;
use std::thread;
use std::time::Duration;

use domain::address::NOTICE_ADDRESS;
use domain::notice::{NoticeSecret, NoticeSender};
use domain::secrets::SecretValue;
use jiff::Timestamp;
use testkit::http::Reply;

use crate::callers::call;
use crate::living::{living, taken_up};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

pub const SECRET: &str = "0123456789abcdef0123456789abcdef";
const TOKEN: &str = "whsec_MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";
/// It names what is not the remote of this site, and another branch.
const PUSH: &[u8] =
    br#"{"ref":"refs/heads/other","repository":{"clone_url":"https://evil.example/x.git"}}"#;

/// Writes the settings of `site`, whose remote is `repository`, for notices from `sender`.
pub fn set_up(site: &Site, repository: &str, sender: &str, certificate: &str) {
    let extra = format!("{certificate}\n[server.notices]\nfrom = \"{sender}\"\n");
    site.settings(repository, &extra);
}

/// Stores `secret` for the notices of `site`.
pub fn store(site: &Site, secret: &str) -> Output {
    let name = ["secret", "set", "repository.notice"];
    let all = [&name[..], &["--environment", "production"]].concat();
    site.whisper(&all, &[], Some(secret.as_bytes()))
}

/// The answer of `server` to a notice of `message`, as `sender` proves it now with `secret`.
pub fn notify(server: &Serving, sender: NoticeSender, secret: &str, message: &[u8]) -> Reply {
    let secret = NoticeSecret::new(SecretValue::new(secret.into()).unwrap()).unwrap();
    let headers = secret.key(sender).unwrap();
    let headers = headers.sign(message, "msg_1", Timestamp::now());
    let headers: Vec<(&str, &str)> = { headers.iter() }
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    call(server.address, "POST", NOTICE_ADDRESS, &headers, message)
}

/// A commit of the origin of `site` with the post `number`, which nobody pulls.
pub fn pushed(site: &Site, number: usize) -> String {
    let post = format!(
        "---\ntitle: Post {number}\nauthor: ana\nstatus: published\ndate: 2026-01-01T00:00:00Z\n---\nText.\n"
    );
    let path = format!("content/posts/p{number}.md");
    site.commit("main", &[(&path, post.as_bytes())])
}

fn origin(site: &Site) -> String {
    site.origin.display().to_string()
}

/// Acceptance scenarios 1 and 3, with each host.
#[test]
fn a_push_is_served_once_its_host_says_so() {
    let site = Site::new(ONE);
    for (number, (sender, secret)) in [
        (NoticeSender::Github, SECRET),
        (NoticeSender::Gitlab, TOKEN),
        (NoticeSender::Gitlab, SECRET),
        (NoticeSender::Forgejo, SECRET),
    ]
    .into_iter()
    .enumerate()
    {
        set_up(&site, &origin(&site), sender.as_str(), "");
        assert_status(&store(&site, secret), 0);
        let server = living(&site);
        let notices = &server.report["notices"];
        assert_eq!(notices["from"], sender.as_str());
        let address = format!("http://localhost:8080{NOTICE_ADDRESS}");
        assert_eq!(notices["address"], address);
        let commit = pushed(&site, number);
        let reply = notify(&server, sender, secret, PUSH);
        assert_eq!((reply.status, reply.body.len()), (202, 0));
        taken_up(&server, &commit);
        assert_eq!(server.get(&format!("/2026/01/01/p{number}/")).status, 200);
        // Another one that brings nothing new says the same.
        assert_eq!(notify(&server, sender, secret, PUSH).status, 202);
        server.log_when(|log| log.matches("the remote was fetched").count() > 1);
        let log = server.log();
        assert_eq!(log.matches("a commit was taken up").count(), 1, "{log}");
        for word in ["evil", secret] {
            assert!(!log.contains(word), "{log}");
        }
        server.stop();
    }
}

/// FR-007: as many as there are, there is one more fetch at most.
#[test]
fn a_hundred_notices_lead_to_two_fetches_at_most() {
    let site = Site::new(ONE);
    let remote = site.serve(None);
    let repository = remote.url("origin");
    let certificate = "repository_certificate = \"authority.pem\"";
    set_up(&site, &repository, "github", certificate);
    assert_status(&store(&site, SECRET), 0);
    let server = Serving::start(&site, &["--log", "info"]);
    // It asks once what the remote has.
    server.log_with(&["the remote has nothing new"]);
    let before = remote.requests();
    // Nobody asks the remote without a notice, or with one that nobody proves.
    pushed(&site, 0);
    for _ in 0..20 {
        let reply = call(server.address, "POST", NOTICE_ADDRESS, &[], PUSH);
        assert_eq!(reply.status, 401);
    }
    assert_eq!(remote.requests(), before);
    let last = pushed(&site, 1);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..25 {
                    let status = notify(&server, NoticeSender::Github, SECRET, PUSH).status;
                    assert!([202, 503].contains(&status), "{status}");
                }
            });
        }
    });
    taken_up(&server, &last);
    let fetches = || server.log().matches("the remote was fetched").count();
    // The other one comes five seconds after the first.
    thread::sleep(Duration::from_secs(6));
    assert!((1..=2).contains(&fetches()), "{}", server.log());
    let log = server.log();
    let refused = log.matches("a notice of new commits was refused").count();
    assert!((1..=2).contains(&refused), "{log}");
}

/// FR-004: it does not start without a secret, and says how to store one; a weak one is not stored.
#[test]
fn it_does_not_start_without_a_good_secret() {
    let site = Site::new(ONE);
    set_up(&site, &origin(&site), "gitlab", "");
    let serve = |format: &str| {
        let all = ["serve", "--listen", "127.0.0.1:0", "--format", format];
        site.whisper(&all, &[], None)
    };
    let output = serve("human");
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(said.contains("no secret `repository.notice`"), "{said}");
    let command = "whisper secret set repository.notice --environment production";
    assert!(said.contains(command), "{said}");
    assert_status(&output, 65);
    let report: serde_json::Value = serde_json::from_slice(&serve("json").stdout).unwrap();
    assert_eq!(report["reason"], "notice_secret");
    let weak = store(&site, "hunter2");
    assert_status(&weak, 2);
    let said = String::from_utf8_lossy(&weak.stderr).into_owned();
    assert!(said.contains("at least 32 characters"), "{said}");
    assert!(!said.contains("hunter2"), "{said}");
}

/// It is off until an operator turns it on.
#[test]
fn a_server_that_was_not_set_up_has_nothing_there() {
    let site = Site::new(ONE);
    let server = living(&site);
    assert!(server.report["notices"].is_null());
    let reply = notify(&server, NoticeSender::Github, SECRET, PUSH);
    assert_eq!(reply.status, 404);
}

/// What a person sees on the terminal.
#[test]
fn the_start_says_whose_notices_are_taken() {
    let site = Site::new(ONE);
    set_up(&site, &origin(&site), "forgejo", "");
    assert_status(&store(&site, SECRET), 0);
    // No machine has this address, so that it ends after it has told all.
    let all = ["serve", "--listen", "203.0.113.9:1", "--format", "human"];
    let said = site.whisper(&all, &[], None);
    let line = format!("notices     from forgejo, at http://localhost:8080{NOTICE_ADDRESS}\n");
    let out = String::from_utf8_lossy(&said.stdout).into_owned();
    assert!(out.contains(&line), "{out}");
    assert!(!out.contains(SECRET), "{out}");
}
