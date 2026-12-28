//! A server that starts when the newest commit cannot be served (specs/040-blue-green-swaps FR-027, SC-012, research R13).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::broken::{all, brought, failing_at, installed, site, titled};
use crate::living::{failed, field, git, living, moved, swapped};
use crate::serving::whisper;
use crate::site_repository::{Site, assert_status};
use crate::swap_failures::answers;

/// What `whisper serve` prints when it does not start.
fn refused(site: &Site) -> String {
    let all = ["serve", "--listen", "127.0.0.1:0", "--format", "json"];
    let output = whisper(site, &all, &[]).output().unwrap();
    assert_ne!(output.status.code(), Some(0));
    String::from_utf8(output.stdout).unwrap()
}

/// Each step that can fail: a server that is started again after it gives the same answers, says what it does not serve,
/// does not try it again, and serves the commit that repairs it.
#[test]
fn a_start_after_a_failure_serves_what_was_served() {
    let site = site();
    let mut server = living(&site);
    for (number, broken) in all().into_iter().enumerate() {
        let name = broken.name;
        let before = answers(&server);
        let earlier = server.report["commit"].as_str().unwrap().to_owned();
        let repaired = broken.repaired(&site, &format!("Title {number}"));
        let commit = brought(&site, &broken.files);
        failed(&server, &commit);
        server.stop();
        server = living(&site);
        let held = &server.report["held_back"];
        assert_eq!(held["commit"], commit.as_str(), "{name}: {held}");
        assert_eq!(held["step"], broken.step, "{name}: {held}");
        assert_eq!(server.report["commit"], earlier.as_str(), "{name}");
        assert_eq!(answers(&server), before, "{name}");
        // The log says it too, once it looked, and nothing was made for it.
        let line = failed(&server, &commit);
        assert_eq!(field(&line, "step"), broken.step, "{name}: {line}");
        let log = server.log();
        // A branch can come without a commit.
        let tried = log.contains("a new instance is made");
        assert!(!tried || broken.step == "repository", "{name}: {log}");
        assert!(log.contains("whisper validate"), "{name}: {log}");
        let commit = brought(&site, &repaired);
        swapped(&server, &commit);
        // That one is what the next start has to come back to.
        server.stop();
        server = living(&site);
        assert_eq!(server.report["commit"], commit.as_str(), "{name}");
        assert!(server.report["held_back"].is_null(), "{name}");
    }
    server.stop();
}

/// What came while no server ran is judged as a swap does.
#[test]
fn what_came_while_no_server_ran_is_judged_too() {
    let site = site();
    let server = living(&site);
    let earlier = server.report["commit"].as_str().unwrap().to_owned();
    server.stop();
    // A good one is served.
    let good = brought(&site, &titled("Good"));
    let server = living(&site);
    assert_eq!(server.report["commit"], good.as_str());
    assert_ne!(good, earlier);
    server.stop();
    let bad = brought(&site, &installed(&failing_at(4)));
    let server = living(&site);
    assert_eq!(server.report["commit"], good.as_str());
    let held = &server.report["held_back"];
    assert_eq!(
        (&held["commit"], &held["step"]),
        (&bad.as_str().into(), &"pages".into())
    );
    assert!(server.get("/recipes/").text().contains("listing:recipes"));
    server.stop();
}

/// Without a commit that was earlier, the newest is served as well as it can be, or not at all.
#[test]
fn without_a_note_a_start_is_as_before() {
    let site = site();
    let first = all().remove(0);
    brought_first(&site, &first.files);
    let said = refused(&site);
    assert!(said.contains("\"refused\""), "{said}");
    let mut repaired = titled("Good");
    repaired.extend(installed(&failing_at(4)));
    let commit = brought(&site, &repaired);
    // A page that nobody has shown before keeps nothing back.
    let server = living(&site);
    assert_eq!(server.report["commit"], commit.as_str());
    assert!(server.report["held_back"].is_null());
    server.log_with(&["a listing, `/recipes/`, is not shown"]);
    server.stop();

    // A note that is damaged is none, and one of another environment too.
    let note = site.work.join("site/ops/served.toml");
    let good = fs::read_to_string(&note).unwrap();
    assert!(good.contains(&commit), "{good}");
    for text in ["schema = 1\n", &good.replace("production", "staging")] {
        fs::write(&note, text).unwrap();
        brought(&site, &first.files);
        let said = refused(&site);
        assert!(said.contains("\"refused\""), "{said}");
        brought(&site, &titled("Good"));
        let server = living(&site);
        assert!(server.report["held_back"].is_null());
        server.stop();
        assert!(fs::read_to_string(&note).unwrap().contains("production"));
    }
}

/// Commits `files` before there is a repository of the server, which gets them with its first start.
fn brought_first(site: &Site, files: &crate::broken::Files) {
    let files = files.iter();
    let files: Vec<(&str, &[u8])> = files
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
}

/// If the commit that was served cannot be served any more either, there is no server, and what was said tells why.
#[test]
fn a_start_can_find_nothing_that_it_can_serve() {
    let site = site();
    let server = living(&site);
    // What comes later is no part of the pack of the first clone.
    let mut files = titled("Earlier");
    files.insert("media/new.txt".to_owned(), b"new".to_vec());
    let earlier = brought(&site, &files);
    swapped(&server, &earlier);
    server.stop();
    // It cannot say which index it uses.
    let unfinished = site.work.join("site/index/present.new");
    fs::create_dir(&unfinished).unwrap();
    let said = refused(&site);
    assert!(said.contains("\"unwritable\""), "{said}");
    fs::remove_dir(&unfinished).unwrap();

    brought(&site, &all().remove(0).files);
    // The files that it delivers have no place.
    let cache = site.work.join("site/cache");
    fs::remove_dir_all(&cache).unwrap();
    fs::write(&cache, "a file").unwrap();
    let said = refused(&site);
    assert!(said.contains("\"unwritable\""), "{said}");
    fs::remove_file(&cache).unwrap();

    // A file of it is gone.
    let file = git(&site, &["rev-parse", &format!("{earlier}:media/new.txt")]);
    let (folder, name) = file.trim().split_at(2);
    let place = site
        .repository()
        .join(".git/objects")
        .join(folder)
        .join(name);
    let aside = site.work.join("aside");
    moved(&place, &aside);
    let said = refused(&site);
    assert!(said.contains("not_sound"), "{said}");
    moved(&aside, &place);
    let server = living(&site);
    assert_eq!(server.report["commit"], earlier.as_str());
    server.stop();
}

/// A server that says that it serves has noted what, so a start can come back to that however the server ends.
#[test]
fn what_is_served_is_noted_before_anybody_is_told() {
    let site = site();
    let server = living(&site);
    let commit = server.report["commit"].as_str().unwrap().to_owned();
    server.kill();
    let note = fs::read_to_string(site.work.join("site/ops/served.toml")).unwrap();
    assert!(note.contains(&commit), "{note}");
}
