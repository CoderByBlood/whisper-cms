//! Plugins are told what visitors find different, once visitors do (specs/039-live-content-updates US6; FR-024 to
//! FR-029).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::PathBuf;

use domain::extension::{Capability, Need};
use jiff::{Timestamp, ToSpan as _};
use serde_json::{Value, json};
use testkit::packages::{Package, modules};

use crate::events::by_whom;
use crate::extensions::acme;
use crate::indexed::present_folder;
use crate::living::{Way, bring, living, taken_up};
use crate::sdk_serve::site_with;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

const FOLLOWER: &str = "fixtures/follower";
const TOLD: &str = "plugins were told of changed content";

/// The plugin `id` that is told of content, and writes that to the log if it may.
fn plugin(id: &str) -> Package {
    Package::plugin(id, "1.0.0")
        .subscribing(&["content.changed"])
        .manifest_with("\"^0.3\"", "\"^0.3.16\"")
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::FollowContent, Need::Required)
}

/// A plugin that writes each event about content to the log.
fn follower() -> (&'static str, Package) {
    (FOLLOWER, plugin(FOLLOWER))
}

/// One that fails when it is told anything.
fn failing() -> (&'static str, Package) {
    let module = "(module (memory (export \"memory\") 1) \
                  (func (export \"whispercms_event\") (param i32 i32) unreachable))";
    let id = "fixtures/failing";
    (id, plugin(id).with("module.wasm", &modules::text(module)))
}

/// A site with a page `about` and these plugins, each granted what it asks.
fn site(packages: &[(&str, Package)]) -> Site {
    let signed = |package: &Package| package.clone().signed(&acme()).unwrap();
    let packages: Vec<_> = { packages.iter() }
        .map(|(id, package)| ((*id).to_owned(), signed(package)))
        .collect();
    let grants: Vec<(String, &[&str])> = { packages.iter() }
        .map(|(id, _)| (id.clone(), &["log", "follow-content"][..]))
        .collect();
    site_with(&packages, &grants)
}

/// Files with their new text, and what is told then.
type Step = (Vec<(&'static str, Vec<u8>)>, Vec<Value>);

/// All changes that the follower of `server` was told, in order.
fn told(server: &Serving) -> Vec<Value> {
    changes(&server.log())
}

fn changes(log: &str) -> Vec<Value> {
    let events = by_whom(log).into_iter();
    let events = events.map(|(id, text)| {
        assert_eq!(id, FOLLOWER);
        let event: Value = serde_json::from_str(&text).unwrap();
        event.get("changes").unwrap().as_array().unwrap().clone()
    });
    events.flatten().collect()
}

/// The same, once there are `count` of them.
fn told_all(server: &Serving, count: usize) -> Vec<Value> {
    let log = server.log_when(|log| changes(log).len() >= count);
    let changes = changes(&log);
    assert_eq!(changes.len(), count, "{log}");
    changes
}

/// The note, once it is of `commit`.
fn noted(site: &Site, commit: &str) -> String {
    let began = std::time::Instant::now();
    loop {
        let text = fs::read_to_string(note(site)).unwrap_or_default();
        if text.contains(commit) {
            return text;
        }
        assert!(began.elapsed().as_secs() < 20, "{commit}: {text}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn note(site: &Site) -> PathBuf {
    site.repository().parent().unwrap().join("ops/told.toml")
}

fn post(title: &str, date: &str, status: &str) -> Vec<u8> {
    format!("---\ntitle: {title}\nauthor: ana\nstatus: {status}\ndate: {date}\n---\nHi\n")
        .into_bytes()
}

const DAY: &str = "2026-01-02T00:00:00Z";
const ONE_POST: &str = "content/posts/one.md";
const ABOUT: &str = "content/pages/about.md";

fn change(change: &str, kind: &str, address: &str) -> Value {
    json!({ "change": change, "kind": kind, "address": address })
}

fn moved(kind: &str, address: &str, former: &str) -> Value {
    json!({ "change": "changed", "kind": kind, "address": address, "former": former })
}

/// Scenarios 1, 3, and 7.
#[test]
fn each_change_that_visitors_can_see_is_told_and_no_other() {
    let site = site(&[follower()]);
    let server = living(&site);
    noted(&site, server.report["commit"].as_str().unwrap());
    let later = Timestamp::now()
        .checked_add(48.hours())
        .unwrap()
        .to_string();
    let steps: [Step; 7] = [
        (
            vec![(ONE_POST, post("One", DAY, "published"))],
            vec![change("published", "post", "/2026/01/02/one/")],
        ),
        // What nobody can see, new, different, and gone again.
        (
            vec![
                ("content/posts/draft.md", post("Hidden", DAY, "draft")),
                (
                    "content/posts/later.md",
                    post("Hidden", &later, "published"),
                ),
            ],
            vec![],
        ),
        (
            vec![
                ("content/posts/draft.md", post("Secret", DAY, "draft")),
                ("content/posts/later.md", post("Hidden", &later, "draft")),
            ],
            vec![],
        ),
        (
            vec![(ONE_POST, post("Uno", DAY, "published"))],
            vec![change("changed", "post", "/2026/01/02/one/")],
        ),
        (
            vec![(ONE_POST, post("Uno\nslug: uno", DAY, "published"))],
            vec![moved("post", "/2026/01/02/uno/", "/2026/01/02/one/")],
        ),
        // Two at once are told by kind and address.
        (
            vec![
                (ONE_POST, post("Uno\nslug: uno", DAY, "draft")),
                (
                    ABOUT,
                    b"---\ntitle: About\nauthor: ana\nstatus: published\n---\nWe\n".to_vec(),
                ),
            ],
            vec![
                change("removed", "post", "/2026/01/02/uno/"),
                change("changed", "page", "/about/"),
            ],
        ),
        (
            vec![(ONE_POST, post("Uno\nslug: uno", DAY, "published"))],
            vec![change("published", "post", "/2026/01/02/uno/")],
        ),
    ];
    let mut expected = Vec::new();
    for (files, told) in steps {
        let files: Vec<(&str, &[u8])> = { files.iter() }
            .map(|(path, bytes)| (*path, bytes.as_slice()))
            .collect();
        let commit = bring(&site, Way::GitPull, &files);
        taken_up(&server, &commit);
        expected.extend(told);
        told_all(&server, expected.len());
        // It notes also what there was nothing to tell of.
        noted(&site, &commit);
    }
    let mut all = told(&server);
    let by = |one: &Value| (one["kind"].to_string(), one["address"].to_string());
    // Which of the kinds comes first is said by the tests of the domain.
    all[3..5].sort_by_key(by);
    expected[3..5].sort_by_key(by);
    assert_eq!(all, expected);
    let log = server.log();
    let says = by_whom(&log).iter().any(|(_, text)| {
        ["draft", "later", "Hidden", "Secret"]
            .iter()
            .any(|word| text.contains(word))
    });
    assert!(!says, "{log}");
    server.stop();
}

/// Scenario 2: nobody visits the site, and nothing is committed.
#[test]
fn a_scheduled_item_is_told_when_its_moment_comes() {
    let site = site(&[follower()]);
    let server = living(&site);
    let soon = Timestamp::now().checked_add(4.seconds()).unwrap();
    let files = [(ONE_POST, post("One", &soon.to_string(), "published"))];
    let commit = bring(&site, Way::GitPull, &[(files[0].0, &files[0].1)]);
    taken_up(&server, &commit);
    noted(&site, &commit);
    let early = told(&server);
    assert!(early.is_empty() || Timestamp::now() >= soon, "{early:?}");
    let all = told_all(&server, 1);
    assert!(Timestamp::now() >= soon);
    assert_eq!(all[0]["change"], "published");
    let address = all[0]["address"].as_str().unwrap();
    // Scenario 4: visitors get it already.
    assert_eq!(server.get(address).status, 200);
}

/// Scenario 5: a plugin that fails each time is put in quarantine, and changes nothing for others.
#[test]
fn a_plugin_that_fails_holds_up_nobody_and_is_not_told_again() {
    let site = site(&[failing(), follower()]);
    let server = living(&site);
    for number in 1..=7 {
        let title = format!("One {number}");
        let files = [(ONE_POST, post(&title, DAY, "published"))];
        let commit = bring(&site, Way::GitPull, &[(files[0].0, &files[0].1)]);
        taken_up(&server, &commit);
        assert!(server.get("/2026/01/02/one/").text().contains(&title));
        told_all(&server, number);
    }
    let log = server.log_with(&["quarantine"]);
    assert_eq!(log.matches(TOLD).count(), 7, "{log}");
}

/// Scenario 6: what a restart brings, also by the configuration.
#[test]
fn a_restart_tells_what_changed_since_the_plugins_were_told() {
    let site = site(&[follower()]);
    site.commit("main", &[(ONE_POST, &post("One", DAY, "published"))]);
    let first = Serving::pulled(&site, &["--log", "info"]);
    noted(&site, first.report["commit"].as_str().unwrap());
    first.stop();

    // The same again.
    let same = Serving::pulled(&site, &["--log", "info"]);
    noted(&site, same.report["commit"].as_str().unwrap());
    assert_eq!(told(&same), [Value::Null; 0]);
    same.stop();

    // Content only.
    let hidden = post("Two", DAY, "draft");
    let new = post("Three", DAY, "published");
    let files: [(&str, &[u8]); 2] = [
        ("content/posts/two.md", &hidden),
        ("content/posts/three.md", &new),
    ];
    site.commit("main", &files);
    let content = Serving::pulled(&site, &["--log", "info"]);
    let commit = content.report["commit"].as_str().unwrap();
    assert_eq!(
        told_all(&content, 1),
        [change("published", "post", "/2026/01/02/three/")]
    );
    let was = noted(&site, commit);
    // The former content is gone, and only what is served is there.
    let there = fs::read_dir(site.work.join("site").join("index")).unwrap();
    let there = there.map(|entry| entry.unwrap().path());
    let folders: Vec<_> = there.filter(|path| path.is_dir()).collect();
    assert_eq!(folders, [present_folder(&site)]);
    content.stop();

    // Another structure of addresses.
    let toml = site_toml(ONE) + "\n[permalinks]\nposts = \"/{slug}/\"\n";
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let expected = [
        moved("post", "/one/", "/2026/01/02/one/"),
        moved("post", "/three/", "/2026/01/02/three/"),
    ];
    let configured = Serving::pulled(&site, &["--log", "info"]);
    let commit = configured.report["commit"].as_str().unwrap();
    assert_eq!(told_all(&configured, 2), expected);
    noted(&site, commit);
    configured.stop();

    // The server ended after it told and before it noted that: it tells it again. What an end in the middle of
    // comparing leaves is no obstacle.
    fs::write(note(&site), was).unwrap();
    let folder = site.work.join("site").join("index").join("99");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("meta.json"), "half").unwrap();
    let again = Serving::pulled(&site, &["--log", "info"]);
    assert_eq!(told_all(&again, 2), expected);
    again.stop();
}

/// Without a note, or with one that is of no use, a server begins from what it serves.
#[test]
fn without_a_note_nothing_is_told() {
    let site = site(&[follower()]);
    let files = [(ONE_POST, post("One", DAY, "published"))];
    let first = Serving::start(&site, &["--log", "info"]);
    let commit = first.report["commit"].as_str().unwrap().to_owned();
    let good = noted(&site, &commit);
    first.stop();
    site.commit("main", &[(files[0].0, &files[0].1)]);
    let gone = good.replace(&commit, &"a".repeat(40));
    let wrong = "plugins are not told what changed before the start";
    let notes: [(Option<String>, Option<&str>); 5] = [
        (None, None),
        (Some(good.replace("production", "staging")), None),
        (Some(gone), Some(wrong)),
        (Some("schema = 1".to_owned()), Some("is damaged")),
        (Some("schema = 9".to_owned()), Some("has the schema 9")),
    ];
    for (text, warning) in notes {
        match &text {
            Some(text) => fs::write(note(&site), text).unwrap(),
            None => fs::remove_file(note(&site)).unwrap(),
        }
        let server = Serving::start(&site, &["--log", "info"]);
        noted(&site, server.report["commit"].as_str().unwrap());
        let log = server.log();
        assert_eq!(changes(&log), [Value::Null; 0], "{text:?}");
        assert_eq!(log.contains(wrong), warning.is_some(), "{log}");
        assert!(warning.is_none_or(|warning| log.contains(warning)), "{log}");
        server.stop();
    }
}

/// Who installs such a plugin later is not told of all that came before.
#[test]
fn a_site_without_such_a_plugin_keeps_the_note_too() {
    let site = site(&[("fixtures/other", Package::plugin("fixtures/other", "1.0.0"))]);
    let server = living(&site);
    let commit = bring(
        &site,
        Way::GitPull,
        &[(ONE_POST, &post("One", DAY, "published"))],
    );
    noted(&site, &commit);
    assert!(!server.log().contains(TOLD));
    assert_status(&site.pull(&[]), 0);
}

/// If the note cannot be written, plugins are told all the same.
#[test]
fn a_note_that_cannot_be_written_is_warned_of() {
    let site = site(&[follower()]);
    let ops = site.repository().parent().unwrap().join("ops");
    fs::create_dir_all(ops.parent().unwrap()).unwrap();
    fs::write(&ops, "a file in its place").unwrap();
    let server = living(&site);
    let one = post("One", DAY, "published");
    let commit = bring(&site, Way::GitPull, &[(ONE_POST, &one)]);
    taken_up(&server, &commit);
    told_all(&server, 1);
    server.log_with(&["plugins may be told the same again after a restart"]);
}
