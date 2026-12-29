//! What plugins notice when another instance takes over, and what stays as the server found it at its start
//! (specs/040-blue-green-swaps US1; FR-016 to FR-018, research R11).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use domain::extension::{Capability, Need};
use testkit::packages::services::Calling;
use testkit::packages::{Package, modules};
use testkit::service::Answering;

use crate::broken::{Files, brought, installed_as};
use crate::callers::store;
use crate::events::by_whom;
use crate::extensions::acme;
use crate::living::{living, swapped};
use crate::sdk_serve::site_with;
use crate::services::{SENT, declared, head, plugin as calls, received, service};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, site_toml};
use crate::swap_failures::indexes;
use crate::themes::shown;

/// The plugin `id` that writes what it is told of to the log.
fn listener(id: &str, events: &[&str]) -> Package {
    let plugin = Package::plugin(id, "1.0.0")
        .subscribing(events)
        .manifest_with("\"^0.3\"", "\"^0.3.16\"")
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::FollowContent, Need::Optional);
    plugin.signed(&acme()).unwrap()
}

/// The text of the policy that grants each of `ids` what a [`listener`] asks for.
fn grants(ids: &[&str]) -> String {
    let one = |id: &&str| {
        format!(
            "\n[grants.\"{id}\"]\ncapabilities = [\"log\", \"observe-requests\", \"follow-content\"]\n"
        )
    };
    let all: Vec<String> = ids.iter().map(one).collect();
    format!("schema = 1\nkind = \"grants\"\n{}", all.concat())
}

fn text(files: &[(&str, String)]) -> Files {
    let files = files.iter();
    files
        .map(|(path, text)| ((*path).to_owned(), text.clone().into_bytes()))
        .collect()
}

/// Where `part` is in `log`, at `from` or after it.
fn position(log: &str, part: &str, from: usize) -> usize {
    let found = log[from..].find(part);
    assert!(found.is_some(), "{part}: {log}");
    from + found.unwrap()
}

/// The start is told before the first visitor comes, and the stop after the last request was answered.
#[test]
fn each_instance_starts_before_its_first_visitor_and_stops_after_its_last() {
    let id = "fixtures/ears";
    let events = ["system.started", "system.stopping", "response.sent"];
    let site = site_with(
        &[(id.to_owned(), listener(id, &events))],
        &[(id.to_owned(), &["log", "observe-requests"])],
    );
    let server = living(&site);
    assert_eq!(server.get("/before/").status, 404);
    let title = site_toml(ONE).replace("Pulled", "Second");
    let commit = brought(&site, &text(&[("site.toml", title)]));
    swapped(&server, &commit);
    assert_eq!(server.get("/after/").status, 404);
    let sent = "event=\"response.sent\"";
    let log = server.log_when(|log| {
        log.contains("the former instance has ended") && log.matches(sent).count() > 1
    });
    let started = "event=\"system.started\"";
    let stopping = "event=\"system.stopping\"";
    let first = position(&log, started, 0);
    let before = position(&log, sent, first);
    let second = position(&log, started, first + 1);
    let taken = position(&log, "the new instance serves the site", second);
    position(&log, sent, taken);
    assert!(before < second, "{log}");
    // Only the former one stops, and it says so before it is gone.
    let stopped = position(&log, stopping, second);
    let ended = position(&log, "the former instance has ended", stopped);
    let told = log.get(stopped - 400..ended).unwrap_or(&log);
    assert!(
        told.contains(server.report["commit"].as_str().unwrap()),
        "{log}"
    );
    assert_eq!(log.matches(stopping).count(), 1, "{log}");
    server.stop();
}

/// Who still asks plugins about the sitemap of the former instance is the last to use its index, which goes then.
#[test]
fn an_index_goes_also_when_plugins_hold_up_its_sitemap() {
    // Each root waits for the one before, so little work takes long.
    let roots = "(f64.sqrt ".repeat(100) + "(local.get $x)" + &")".repeat(100);
    let slow = format!(
        r#"(module (memory (export "memory") 1)
            (func (export "whispercms_event") (param i32 i32) (local $left i32) (local $x f64)
                (local.set $left (i32.const 150000))
                (local.set $x (f64.const 1e300))
                (loop
                    (local.set $x (f64.add (f64.const 1e300) {roots}))
                    (br_if 0 (local.tee $left (i32.sub (local.get $left) (i32.const 1)))))
                (f64.store (i32.const 0) (local.get $x))))"#
    );
    let ids: Vec<String> = (0..16).map(|n| format!("fixtures/slow-{n}")).collect();
    let packages: Vec<_> = { ids.iter() }
        .map(|id| {
            let plugin = Package::plugin(id, "1.0.0")
                .subscribing(&["sitemap.entries"])
                .manifest_with("\"^0.3\"", "\"^0.3.15\"")
                .requesting(Capability::GuideCrawlers, Need::Required)
                .with("module.wasm", &modules::text(&slow));
            (id.clone(), plugin.signed(&acme()).unwrap())
        })
        .collect();
    let granted: Vec<(String, &[&str])> = { ids.iter() }
        .map(|id| (id.clone(), &["guide-crawlers"][..]))
        .collect();
    let site = site_with(&packages, &granted);
    // Each is asked about a hundred at a time, so they are busy for longer than the swap takes.
    let post =
        "---\ntitle: P\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n";
    let paths: Vec<String> = (0..400).map(|n| format!("content/posts/p{n}.md")).collect();
    let posts: Vec<_> = { paths.iter() }
        .map(|path| (path.as_str(), post.as_bytes()))
        .collect();
    site.commit("main", &posts);
    // They are asked once the site is served, and the next instance is without them.
    let server = living(&site);
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let commit = brought(&site, &text(&[("policy/grants.toml", grants(&ids))]));
    swapped(&server, &commit);
    server.log_when(|_| indexes(&site) == 1);
    assert_eq!(indexes(&site), 1);
    server.stop();
}

/// A change of content that comes with another configuration is told once, by the new instance, also to a plugin that came
/// with it.
#[test]
fn changed_content_is_told_once_and_to_a_new_plugin_too() {
    let (old, new) = ("fixtures/old", "fixtures/new");
    let follower = |id| listener(id, &["content.changed"]);
    let site = site_with(
        &[(old.to_owned(), follower(old))],
        &[(old.to_owned(), &["log", "follow-content"])],
    );
    let server = living(&site);
    let post =
        "---\ntitle: One\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n";
    let mut files = installed_as(new, &follower(new));
    files.extend(text(&[
        ("policy/grants.toml", grants(&[old, new])),
        ("content/posts/one.md", post.to_owned()),
    ]));
    let commit = brought(&site, &files);
    swapped(&server, &commit);
    server.log_when(|log| by_whom(log).len() >= 2);
    // Whoever is told twice is told soon.
    std::thread::sleep(std::time::Duration::from_millis(600));
    let log = server.log();
    let mut who = by_whom(&log);
    who.sort();
    let ids: Vec<&str> = who.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, [new, old], "{log}");
    assert!(
        who.iter()
            .all(|(_, text)| text.contains("/2026/01/02/one/")),
        "{log}"
    );
    server.stop();
}

/// The settings of the machine are those of the start; a secret is read when an instance needs it.
#[test]
fn settings_stay_and_secrets_are_read_again() {
    let (keyed, host) = service(vec![Answering::Echo]);
    let call = head(&host, "GET", "/", "");
    let calling = Calling {
        at_events: &[(SENT, &[(call.as_str(), b"")])],
        ..Calling::default()
    };
    let tables = declared(&host, "key = { bearer = \"mail\" }");
    let shop = calls("acme/shop", &tables, &calling);
    let site: Site = shown(None, &[("acme/shop", &shop)]);
    let server: Serving = living(&site);
    server.get("/about/");
    server.log_with(&["no-key"]);
    // Neither of these does anything by itself.
    store(
        &site,
        "plugin.acme.shop.mail",
        "production",
        "open-sesame-73912",
    );
    fs::write(site.work.join("settings.toml"), "nonsense").unwrap();
    let toml = fs::read_to_string(site.origin.join("site.toml")).unwrap();
    let toml = toml.replacen("title = \"", "title = \"New ", 1);
    let commit = brought(&site, &text(&[("site.toml", toml)]));
    swapped(&server, &commit);
    server.get("/about/");
    let calls = received(&keyed, 1);
    let key = calls.first().map(|call| call.header("authorization"));
    assert_eq!(key, Some(vec!["Bearer open-sesame-73912"]));
    server.stop();
}
