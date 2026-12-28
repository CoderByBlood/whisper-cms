//! What docs/guide/live-content.md says is what the server does (specs/039-live-content-updates US8; FR-033, SC-012). Its plugin
//! is in docs/guide/extensions.md, which `follows_docs` builds and tests in both languages.

use application::live::Why;
use domain::address::NOTICE_ADDRESS;
use domain::notice::NoticeSender;

use crate::live_notice::{SECRET, notify, store};
use crate::living::{living, taken_up};
use crate::site_repository::{ONE, Site, assert_status};
use crate::theme_docs::blocks;

const DOCS: &str = include_str!("../../../../docs/guide/live-content.md");

/// Where the server says what became of a commit, a notice, and a fetch.
const SAYING: [&str; 4] = [
    include_str!("../../src/follow.rs"),
    include_str!("../../src/instances.rs"),
    include_str!("../../src/fetch.rs"),
    include_str!("../../../adapter-http/src/notice.rs"),
];

/// Lines about what needs nobody, or that only tell more of another one.
const NOT_IN_THE_TABLE: [&str; 2] = [
    "a problem of a file",
    "what changes left behind stays for now",
];

/// The messages for the log in `source`: texts alone at the end of what is told, or after its fields.
fn messages(source: &'static str) -> Vec<&'static str> {
    let told = source.split("tracing::").skip(1).filter(|rest| {
        ["info!", "warn!", "error!"]
            .iter()
            .any(|level| rest.starts_with(level))
    });
    let ends = told.filter_map(|rest| {
        let (told, _) = rest
            .split_once("\n        )")
            .into_iter()
            .chain(rest.split_once(");"))
            .min_by_key(|(told, _)| told.len())?;
        told.trim_end().strip_suffix('"')?.rsplit_once('"')
    });
    ends.map(|(_, message)| message)
        .filter(|message| !message.starts_with('{'))
        .collect()
}

#[test]
fn each_line_of_the_log_is_in_the_guide_with_what_to_do() {
    let table = DOCS
        .split_once("| The log says |")
        .map_or("", |(_, after)| after);
    let rows: Vec<&str> = table
        .lines()
        .take_while(|line| line.ends_with('|'))
        .collect();
    let mut all = 0;
    for message in SAYING.into_iter().flat_map(messages) {
        all += 1;
        if NOT_IN_THE_TABLE.contains(&message) {
            continue;
        }
        let first = |row: &&&str| {
            row.split('|')
                .nth(1)
                .is_some_and(|cell| cell.contains(message))
        };
        let row = rows.iter().find(first);
        let to_do = row
            .and_then(|row| row.split('|').nth(2))
            .unwrap_or_default();
        assert!(to_do.trim().len() > 10, "{message}: {row:?}");
    }
    assert!(all >= 17, "{all}");
    for why in Why::KINDS {
        assert!(DOCS.contains(&format!("`{why}`")), "{why}");
    }
}

/// Its steps, one after the other, for each host.
#[test]
fn a_server_that_is_set_up_as_the_guide_says_takes_notices() {
    let settings: Vec<(&str, String)> = blocks(DOCS, "live");
    let [(_, settings)] = settings.as_slice() else {
        panic!("{settings:?}");
    };
    let shown = settings.trim_start_matches("[server.notices]\n");
    assert_eq!(shown, "from = \"github\"\n");
    assert!(DOCS.contains("whisper secret set repository.notice --environment production"));
    for sender in NoticeSender::ALL {
        assert!(DOCS.contains(&format!("`\"{sender}\"`")) || shown.contains(sender.as_str()));
        let site = Site::new(ONE);
        let settings = settings.replace("github", sender.as_str());
        site.settings(&site.origin.display().to_string(), &settings);
        assert_status(&store(&site, SECRET), 0);
        let server = living(&site);
        let post =
            "---\ntitle: A\nauthor: ana\nstatus: published\ndate: 2026-01-01T00:00:00Z\n---\nHi\n";
        let commit = site.commit("main", &[("content/posts/a.md", post.as_bytes())]);
        let reply = notify(&server, sender, SECRET, b"{}");
        assert!(DOCS.contains(&format!("| {} |", reply.status)));
        assert_eq!(reply.status, 202);
        taken_up(&server, &commit);
    }
    assert!(DOCS.contains(&format!("https://example.com{NOTICE_ADDRESS}")));
}
