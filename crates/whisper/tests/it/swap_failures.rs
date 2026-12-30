//! A change of the configuration that does not work changes nothing (specs/040-blue-green-swaps US3; FR-007, FR-009,
//! FR-010, FR-019, FR-020; SC-005, SC-011).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use testkit::http::Reply;

use crate::broken::{all, brought, failing_at, installed, site, titled};
use crate::living::{Way, bring, everything, failed, field, git, living, moved, swapped, taken_up};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::ROUTES;

/// An address with its status, headers, and text.
pub type Answered = (String, u16, Vec<(String, String)>, String);

/// What `server` answers wherever its pages lead, without the time of the answer.
pub fn answers(server: &Serving) -> Vec<Answered> {
    let known =
        BTreeSet::from(["/", "/search/?q=First", "/sitemap.xml", "/none/"].map(str::to_owned));
    let of = |(address, reply): (String, Reply)| {
        let mut headers = reply.headers.clone();
        headers.retain(|(name, _)| name != "date");
        let text = reply.text();
        (address, reply.status, headers, text)
    };
    everything(server, &known).into_iter().map(of).collect()
}

/// The numbers of the folders with an index that `site` has.
pub fn indexes(site: &Site) -> usize {
    let folder = site.work.join("site/index");
    let entries = fs::read_dir(folder).unwrap();
    entries
        .filter(|entry| entry.as_ref().unwrap().path().is_dir())
        .count()
}

/// Each step that can fail, one after the other at one server: every answer stays, the newer content waits, and the
/// commit that repairs it is served at once.
#[test]
fn what_fails_at_a_step_changes_nothing() {
    let site = site();
    let server = living(&site);
    for (number, broken) in all().into_iter().enumerate() {
        let name = broken.name;
        let before = answers(&server);
        let repaired = broken.repaired(&site, &format!("Title {number}"));
        let commit = brought(&site, &broken.files);
        let line = failed(&server, &commit);
        assert_eq!(field(&line, "step"), broken.step, "{name}: {line}");
        let log = server.log_when(|log| log.contains(broken.says));
        let from = log.find(&line).unwrap();
        assert!(log[from..].contains(broken.says), "{name}: {log}");
        assert_eq!(answers(&server), before, "{name}");
        // Content that comes after it waits with it.
        let text = "---\ntitle: Later\nauthor: ana\nstatus: published\ndate: 2026-01-03T00:00:00Z\n---\nHi\n";
        let later = bring(
            &site,
            Way::GitPull,
            &[("content/posts/later.md", text.as_bytes())],
        );
        failed(&server, &later);
        assert_eq!(answers(&server), before, "{name}");
        let commit = brought(&site, &repaired);
        swapped(&server, &commit);
        let page = server.get_in_time("/2026/01/03/later/", |reply| reply.status == 200);
        assert_eq!(page.status, 200, "{name}");
        // Nothing of what was given up stays. The former instance may still end.
        assert_eq!(settled(&server, &site, 1), 1, "{name}");
        assert_eq!(server.get("/_whisper/health").status, 200);
        let gone = bring(
            &site,
            Way::GitPull,
            &[(
                "content/posts/later.md",
                b"---\ntitle: Later\nauthor: ana\nstatus: draft\n---\nHi\n",
            )],
        );
        taken_up(&server, &gone);
    }
    server.stop();
}

/// A commit that takes the broken change back is one with content only: no instance is made for it.
#[test]
fn a_change_that_is_taken_back_needs_no_instance() {
    let site = site();
    let server = living(&site);
    let first = titled("Pulled");
    let commit = brought(&site, &titled("With \\q"));
    assert_eq!(field(&failed(&server, &commit), "step"), "configuration");
    let commit = brought(&site, &first);
    taken_up(&server, &commit);
    assert!(!server.log().contains("the new instance serves"));
    server.stop();
}

/// A theme that fails at the kind of one route never gets a visitor, for each kind of page (SC-011).
#[test]
fn a_theme_that_fails_at_one_kind_of_page_is_never_seen() {
    let site = site();
    let server = living(&site);
    let mut tried = 0;
    for (number, route) in ROUTES.iter().enumerate() {
        // Archives of authors and days are no kinds of FR-007, and nothing leads to the fallback.
        if ["GET author-archive", "GET date-archive", "GET fallback"].contains(route) {
            continue;
        }
        let commit = brought(&site, &installed(&failing_at(number)));
        let line = failed(&server, &commit);
        assert_eq!(field(&line, "step"), "pages", "{route}: {line}");
        tried += 1;
    }
    assert_eq!(tried, 8);
    assert!(server.get("/").text().contains("GET home"));
    server.stop();
}

/// One that takes too long is given up, and nothing of it stays. It is tried again, but not at once.
#[test]
fn one_that_takes_too_long_is_given_up() {
    let site = site();
    let all = ["--log", "info", "--minute", "200", "--making", "1"];
    let server = Serving::start(&site, &all);
    let commit = brought(&site, &titled("Slow"));
    let line = failed(&server, &commit);
    assert!(line.contains("it took longer than 0.001 seconds"), "{line}");
    assert!(line.contains(" next="), "{line}");
    let again = |log: &str| log.matches("a new instance is made").count() > 1;
    let log = server.log_when(again);
    assert!(again(&log), "{log}");
    assert!(server.get("/").text().contains("Pulled"));
    assert_eq!(settled(&server, &site, 1), 1);
    assert!(!server.log().contains("the new instance serves"));
    server.stop();
}

#[test]
fn a_fault_is_told_as_a_failure() {
    let output = crate::process::run(&["self-test", "--swap"], &[]).unwrap();
    let said = crate::process::text(&output.stderr);
    assert!(said.contains("WhisperCMS has a fault"), "{said}");
    assert!(said.contains("step=\"repository\""), "{said}");
}

/// While one that took too long is still being made, no other is begun: the next try says so.
#[test]
fn no_two_are_made_at_once() {
    let site = site();
    let all = ["--log", "info", "--minute", "200", "--making", "1"];
    let server = Serving::start(&site, &all);
    // Whoever makes an instance waits for this, as for another process that uses the folder.
    let held = fs::File::create(site.work.join("site/index/folders.lock")).unwrap();
    held.lock().unwrap();
    let commit = brought(&site, &titled("Slow"));
    failed(&server, &commit);
    server.log_with(&["an instance that took too long is still being made"]);
    assert_eq!(server.log().matches("a new instance is made").count(), 1);
    held.unlock().unwrap();
    assert!(server.get("/").text().contains("GET home"));
    server.stop();
}

/// Moves the server of `site` to a commit with another title whose objects it has, without a file that the commit has too.
/// Gives the commit, and where the file is and belongs.
fn moved_to_a_part(site: &Site, title: &str) -> (String, PathBuf, PathBuf) {
    let files = titled(title);
    let files: Vec<(&str, &[u8])> = { files.iter() }
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .chain([("media/new.txt", title.as_bytes())])
        .collect();
    let commit = site.commit("main", &files);
    let origin = site.origin.display().to_string();
    git(site, &["fetch", "--quiet", &origin, "main"]);
    let blob = git(site, &["rev-parse", &format!("{commit}:media/new.txt")]);
    let (folder, name) = blob.trim().split_at(2);
    let place = site
        .repository()
        .join(".git/objects")
        .join(folder)
        .join(name);
    let aside = site.work.join("aside");
    moved(&place, &aside);
    git(site, &["update-ref", "refs/heads/main", &commit]);
    (commit, aside, place)
}

/// What is missing from the repository, and an index folder that cannot be used, can come back: the present instance goes
/// on, and the commit is tried again.
#[test]
fn what_can_pass_is_tried_again() {
    let site = site();
    let server = living(&site);
    let (commit, aside, place) = moved_to_a_part(&site, "Whole");
    let line = failed(&server, &commit);
    assert!(line.contains("the repository is not sound"), "{line}");
    assert!(line.contains(" next=") && !line.contains("\\n"), "{line}");
    assert!(server.get("/").text().contains("GET home"));
    moved(&aside, &place);
    swapped(&server, &commit);

    let lock = site.work.join("site/index/folders.lock");
    server.log_when(|_| indexes(&site) == 1);
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    let commit = brought(&site, &titled("Again"));
    let line = failed(&server, &commit);
    assert_eq!(field(&line, "step"), "content", "{line}");
    assert!(line.contains(" next="), "{line}");
    fs::remove_dir(&lock).unwrap();
    swapped(&server, &commit);

    // An instance that is made, but whose index cannot be said to be the present one, is given up with its index.
    let unfinished = site.work.join("site/index/present.new");
    server.log_when(|_| indexes(&site) == 1);
    // Somebody uses it, so that no server removes it, nor before it is said to be used.
    let making = fs::File::create(&lock).unwrap();
    making.lock().unwrap();
    fs::create_dir(&unfinished).unwrap();
    let used = fs::File::create(unfinished.join("in_use")).unwrap();
    used.lock_shared().unwrap();
    drop(making);
    let commit = brought(&site, &titled("Present"));
    let line = failed(&server, &commit);
    assert_eq!(field(&line, "step"), "exchange", "{line}");
    assert!(line.contains(" next="), "{line}");
    assert!(server.get("/").text().contains("GET home"));
    let left = settled(&server, &site, 2);
    assert_eq!(left, 2, "the present one, and what is no index");
    drop(used);
    // The server may be the one that removes it.
    let _ = fs::remove_dir_all(&unfinished);
    swapped(&server, &commit);
    server.stop();
}

/// How many indexes there are once there are `count`, or after a while. Counted once: the next try, which makes another
/// one for a moment, can begin at any time.
fn settled(server: &Serving, site: &Site, count: usize) -> usize {
    let mut found = 0;
    server.log_when(|_| {
        found = indexes(site);
        found == count
    });
    found
}
