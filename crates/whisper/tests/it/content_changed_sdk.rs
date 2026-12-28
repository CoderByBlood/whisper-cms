//! A plugin of each language that follows content, and looks up what it is told of (specs/039-live-content-updates US6,
//! contracts/sdk.md; FR-026, FR-027).

use crate::living::{Way, bring, living, taken_up};
use crate::sdk_serve::{built, said_by, site_with};
use crate::serving::Serving;

const FOLLOWER: &str = "fixtures/follower";
const POST: &str = "content/posts/one.md";

fn post(title: &str, status: &str) -> Vec<u8> {
    format!(
        "---\ntitle: {title}\nauthor: ana\nstatus: {status}\ndate: 2026-01-02T00:00:00Z\n---\nHi\n"
    )
    .into_bytes()
}

/// What the plugin of `server` said, once that is `count` lines.
fn said(server: &Serving, count: usize) -> Vec<String> {
    said_by(
        &server.log_when(|log| said_by(log, FOLLOWER).len() >= count),
        FOLLOWER,
    )
}

fn in_language(language: &str) {
    let package = built(language, "follower");
    let manifest = package.text("extension.toml");
    let events = "events = [\"system.started\", \"system.stopping\", \"content.changed\"]";
    for part in ["host_interface = \"^0.3.16\"", events] {
        assert!(manifest.contains(part), "{language}: {part}: {manifest}");
    }
    let packages = [(FOLLOWER.to_owned(), package)];
    let all: &[&str] = &["log", "follow-content", "read-content"];
    let some: &[&str] = &["log", "follow-content"];
    for (grants, denied) in [
        (all, None),
        (some, Some("the site does not grant `read-content`")),
    ] {
        let site = site_with(&packages, &[(FOLLOWER.to_owned(), grants)]);
        let server = living(&site);
        let title = |title: &'static str| denied.unwrap_or(title);
        let mut expected = vec![format!("started with {}", title("About"))];
        assert_eq!(said(&server, 1), expected);
        let slug = "One\nslug: uno";
        for (text, line) in [
            (
                post("One", "published"),
                format!("published post /2026/01/02/one/: {}, 1 of 1", title("One")),
            ),
            (
                post(slug, "published"),
                format!(
                    "changed post /2026/01/02/uno/ from /2026/01/02/one/: {}, 1 of 1",
                    title("One")
                ),
            ),
            // What visitors do not find, no plugin does.
            (
                post(slug, "draft"),
                format!(
                    "removed post /2026/01/02/uno/: {}, 1 of 1",
                    title("nothing")
                ),
            ),
        ] {
            let commit = bring(&site, Way::GitPull, &[(POST, &text)]);
            taken_up(&server, &commit);
            expected.push(line);
            assert_eq!(said(&server, expected.len()), expected, "{language}");
        }
        server.stop();
    }
}

#[test]
fn a_plugin_in_rust_follows_content() {
    in_language("rust");
}

#[test]
fn a_plugin_in_assemblyscript_follows_content() {
    in_language("assemblyscript");
}
