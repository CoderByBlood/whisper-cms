//! A server whose remote is ahead, away, or silent (specs/039-live-content-updates US7; FR-008, FR-034): what is served does not
//! depend on it.

use std::fs;
use std::time::{Duration, Instant};

use domain::notice::NoticeSender;
use testkit::git::Pace;

use crate::live_notice::{SECRET, notify, pushed, set_up, store};
use crate::living::{Way, bring, git, living, living_as, taken_up};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, TOKEN, TWO, assert_status};

const NEW: &str = "the remote has commits that are not here; `whisper pull` gets them";
const NOTHING: &str = "the remote has nothing new";
const UNASKED: &str = "the remote could not be asked";
const AGAIN: &str = "a fetch failed, and is tried again";
const STAYS: &str = "a branch of the remote cannot be followed, and stays as it is here";
const GIVEN_UP: &str = "fetching is given up until the next notice";

/// A site whose server has its repository already.
fn cloned() -> Site {
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    site
}

/// Acceptance scenarios 5 and 6: a start says what the remote has, once, and gets none of it.
#[test]
fn a_start_says_what_the_remote_has_and_serves_what_is_here() {
    let site = cloned();
    let here = site.head("main");
    let server = living(&site);
    server.log_with(&[NOTHING]);
    server.stop();

    let there = pushed(&site, 1);
    let server = living(&site);
    assert_eq!(server.report["commit"], here.as_str());
    let commit = format!("commit={there}");
    server.log_with(&[NEW, "environment=production", &commit]);
    assert_eq!(server.get("/2026/01/01/p1/").status, 404);
    let all = git(&site, &["cat-file", "--batch-all-objects", "--batch-check"]);
    assert!(!all.contains(&there), "{all}");
    assert_eq!(server.log().matches(NEW).count(), 1);
    // The command of the line does what it says.
    assert_status(&site.pull(&[]), 0);
    taken_up(&server, &there);
    assert_eq!(server.get("/2026/01/01/p1/").status, 200);
}

/// Neither a remote that is away nor one that never answers is noticed by visitors, nor by who starts or stops the server.
#[test]
fn a_start_does_not_wait_for_the_remote() {
    let site = Site::new(ONE);
    let remote = site.serve(None);
    assert_status(&site.pull(&[]), 0);
    remote.answer(Pace::Silent);
    let before = remote.requests();
    let server = living(&site);
    assert_eq!(server.get("/").status, 200);
    let began = Instant::now();
    while remote.requests() == before {
        assert!(began.elapsed() < Duration::from_mins(1));
        std::thread::sleep(Duration::from_millis(10));
    }
    let log = server.log();
    for said in [NEW, NOTHING, UNASKED] {
        assert!(!log.contains(said), "{log}");
    }
    // It ends while it asks.
    let began = Instant::now();
    server.stop();
    assert!(began.elapsed() < Duration::from_secs(20));

    drop(remote);
    let server = living(&site);
    let log = server.log_with(&["WARN", UNASKED, "reason="]);
    assert_eq!(log.matches(UNASKED).count(), 1, "{log}");
    assert_eq!(server.get("/").status, 200);
}

/// Acceptance scenarios 1 to 4: it tries again six times, with longer and longer pauses, and then waits for a notice.
#[test]
fn a_fetch_is_tried_again_six_times_and_after_the_next_notice() {
    let site = cloned();
    set_up(&site, &site.origin.display().to_string(), "github", "");
    assert_status(&store(&site, SECRET), 0);
    // So that all six are over in two seconds.
    let server = Serving::start(&site, &["--log", "info", "--minute", "25"]);
    server.log_with(&[NOTHING]);
    let notice = || {
        assert_eq!(
            notify(&server, NoticeSender::Github, SECRET, b"{}").status,
            202
        );
    };
    let elsewhere = site.work.join("elsewhere");
    let away = || fs::rename(&site.origin, &elsewhere).unwrap();
    let back = || fs::rename(&elsewhere, &site.origin).unwrap();

    let first = pushed(&site, 1);
    away();
    notice();
    let log = server.log_with(&["ERROR", GIVEN_UP]);
    assert_eq!(log.matches(AGAIN).count(), 6, "{log}");
    assert_eq!(server.get("/").status, 200);
    // It does nothing by itself any more.
    back();
    std::thread::sleep(Duration::from_millis(500));
    assert!(!server.log().contains(&first), "{}", server.log());
    notice();
    taken_up(&server, &first);

    // It is back before the last try.
    let second = pushed(&site, 2);
    away();
    notice();
    server.log_when(|log| log.matches(AGAIN).count() > 6);
    back();
    taken_up(&server, &second);
    assert_eq!(server.log().matches(GIVEN_UP).count(), 1);
    server.stop();
}

/// What the remote asks for is read at each fetch, so that a new token needs no restart; none is ever told.
#[test]
fn a_new_token_is_used_without_a_restart() {
    let site = Site::new(ONE);
    let remote = site.serve(Some(TOKEN));
    site.store_token("production", TOKEN);
    let certificate = "repository_certificate = \"authority.pem\"";
    set_up(&site, &remote.url("origin"), "github", certificate);
    assert_status(&store(&site, SECRET), 0);
    let server = living_as(&site, "production");
    server.log_with(&[NOTHING]);
    site.store_token("production", "expired");
    let commit = pushed(&site, 1);
    let notice = || {
        assert_eq!(
            notify(&server, NoticeSender::Github, SECRET, b"{}").status,
            202
        );
    };
    notice();
    server.log_with(&[AGAIN]);
    site.store_token("production", TOKEN);
    notice();
    taken_up(&server, &commit);
    let log = server.log();
    assert!(!log.contains(TOKEN) && !log.contains("expired"), "{log}");
}

/// Its repository is somewhere on this machine, and only what is brought there by hand is new.
#[test]
fn a_site_without_a_remote_asks_nobody() {
    let site = cloned();
    let settings = site.work.join("settings.toml");
    let with = fs::read_to_string(&settings).unwrap();
    let without = with.lines().filter(|line| {
        !line.starts_with("repository = ") && !line.starts_with("trusted_commit = ")
    });
    let without: Vec<&str> = without.collect();
    let trusted = format!("trusted_commit = \"{}\"\n", site.trusted);
    fs::write(&settings, trusted + &without.join("\n")).unwrap();
    let server = living(&site);
    let post =
        b"---\ntitle: Here\nauthor: ana\nstatus: published\ndate: 2026-01-01T00:00:00Z\n---\nHi\n";
    let commit = bring(&site, Way::GitCommit, &[("content/posts/here.md", post)]);
    let log = server.log_with(&["a commit was taken up", &commit]);
    for said in [NEW, NOTHING, UNASKED] {
        assert!(!log.contains(said), "{log}");
    }
    server.stop();
}

/// What became of a branch at the remote that nobody can follow.
#[test]
fn a_branch_that_is_gone_or_rewritten_at_the_remote_stays_here_and_is_told() {
    let site = Site::new(TWO);
    set_up(&site, &site.origin.display().to_string(), "github", "");
    assert_status(&store(&site, SECRET), 0);
    let here = pushed(&site, 1);
    assert_status(&site.pull(&["--environment", "production"]), 0);
    let server = living_as(&site, "production");
    let notice = || {
        assert_eq!(
            notify(&server, NoticeSender::Github, SECRET, b"{}").status,
            202
        );
    };
    let origin = |arguments: &[&str]| {
        site.git.run(&site.origin, arguments).unwrap();
    };
    origin(&["branch", "--quiet", "--delete", "--force", "staging"]);
    notice();
    let gone = "the remote does not have the branch any more";
    server.log_with(&[STAYS, "environment=staging", gone]);

    origin(&["reset", "--quiet", "--hard", &site.trusted]);
    pushed(&site, 2);
    notice();
    let rewritten = "the remote's history was rewritten, so the branch was not moved";
    server.log_with(&["environment=production", rewritten]);
    assert_eq!(server.get("/2026/01/01/p1/").status, 200);
    assert_eq!(server.get("/2026/01/01/p2/").status, 404);
    assert_eq!(git(&site, &["rev-parse", "main"]).trim(), here);
    server.stop();
}

/// Visitors are served while the repository of the server is away, and once it is back so is all that was new.
/// Windows does not rename a folder in which files are open.
#[cfg(unix)]
#[test]
fn a_repository_that_is_away_is_told_and_nothing_is_lost() {
    let site = cloned();
    set_up(&site, &site.origin.display().to_string(), "github", "");
    assert_status(&store(&site, SECRET), 0);
    let server = Serving::start(&site, &["--log", "info", "--minute", "200"]);
    server.log_with(&[NOTHING]);
    let aside = site.work.join("aside");
    fs::rename(site.repository(), &aside).unwrap();
    server.log_with(&[
        "ERROR",
        "a change could not be taken up, and is tried again",
    ]);
    let commit = pushed(&site, 1);
    assert_eq!(
        notify(&server, NoticeSender::Github, SECRET, b"{}").status,
        202
    );
    server.log_with(&[AGAIN]);
    assert_eq!(server.get("/").status, 200);
    fs::rename(&aside, site.repository()).unwrap();
    taken_up(&server, &commit);
    server.stop();
}

/// Where the server notes what its plugins were told is not usable: that is said, and the site is served.
#[test]
fn a_note_that_cannot_be_written_is_told() {
    let site = cloned();
    let folder = site.repository().parent().unwrap().join("ops");
    fs::write(&folder, "no folder").unwrap();
    let server = living(&site);
    server.log_with(&["plugins may be told the same again after a restart"]);
    assert_eq!(server.get("/").status, 200);
    server.stop();
}
