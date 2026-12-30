//! The first start after an update of WhisperCMS builds the index again, once, and says why
//! (specs/089-page-feed-repairs FR-018, SC-004, contracts/templates.md).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use application::index::{
    ContentIndex as _, IndexBuild, IndexRebuild as _, IndexStore as _, PROGRAM,
};
use serde_json::Value;

use crate::broken::brought;
use crate::indexed::present;
use crate::living::{living, taken_up};
use crate::process::text;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

const HELLO: &[u8] = b"+++\ntitle = \"Hello\"\nauthor = \"ana\"\nstatus = \"published\"\ndate = 2026-12-17T00:00:00Z\n+++\nBody\n";

/// A site whose index is that of its commit, but of WhisperCMS 0.0.1, and has nothing in it.
fn of_an_older_program() -> Site {
    let site = Site::new(ONE);
    site.commit("main", &[("content/posts/hello.md", HELLO)]);
    assert_status(&site.pull(&[]), 0);
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    let index = present(&site);
    let build = index.open().unwrap().build().clone();
    let build = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build
    };
    let rebuild = index.rebuild(&build.types).unwrap();
    rebuild.commit(&build).unwrap();
    site
}

#[test]
fn the_first_start_after_an_update_builds_the_index_once() {
    let site = of_an_older_program();
    let first = living(&site);
    follows_the_schema(&first.report);
    assert_eq!(first.report.get("index").unwrap(), "renewed");
    assert_eq!(first.get("/2026/12/17/hello/").status, 200);
    // The next commit is taken up as with any other index.
    let new = ("content/pages/new.md".to_owned(), HELLO.to_vec());
    let next = brought(&site, &[new].into());
    taken_up(&first, &next);
    first.stop();
    let second = Serving::start(&site, &[]);
    assert_eq!(second.report.get("index").unwrap(), "reused");
    second.stop();
}

/// Said to people too, here by a start that ends as its address is taken.
#[test]
fn a_start_says_that_the_index_was_built_for_this_version() {
    let site = of_an_older_program();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let output = site.whisper(&["serve", "--listen", &address], &[], None);
    assert_status(&output, 69);
    let said = text(&output.stdout);
    let line = "\nindex       built for this version, 1 post, 0 pages\n";
    assert!(said.contains(line), "{said}");
}

#[test]
fn a_command_that_needs_the_index_names_both_versions() {
    let site = of_an_older_program();
    let output = site.whisper(&["content", "list", "--format", "json"], &[], None);
    assert_status(&output, 65);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.get("reason").unwrap(), "other_program");
    let output = site.whisper(&["content", "list"], &[], None);
    assert_status(&output, 65);
    let said = text(&output.stderr);
    let both = format!(
        "was built by WhisperCMS 0.0.1, and this is {PROGRAM}; run `whisper rebuild-index`"
    );
    assert!(said.contains(&both), "{said}");
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
    assert_status(&site.whisper(&["content", "list"], &[], None), 0);
}
