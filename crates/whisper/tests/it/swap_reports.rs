//! What an operator is told of a changed configuration (specs/040-blue-green-swaps US5; FR-023, FR-024,
//! contracts/operations.md). The metrics and the span are in `live_reports`.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fmt::Write as _;
use std::fs;
use std::process::Stdio;

use crate::broken::{brought, site, titled};
use crate::living::{failed, field, living, swapped};
use crate::process::to_be_killed;
use crate::serving::{Serving, whisper};
use crate::site_repository::{ONE, site_toml};

/// A word of the site, which is nowhere else.
const WORD: &str = "Tarpaulin";

/// The line of the log of `server` that has all of these `parts`.
fn line(server: &Serving, parts: &[&str]) -> String {
    let of_it = |line: &&str| parts.iter().all(|part| line.contains(part));
    let log = server.log_when(|log| log.lines().any(|line| of_it(&line)));
    let line = log.lines().find(of_it).map(str::to_owned);
    assert!(line.is_some(), "{parts:?}: {log}");
    line.unwrap()
}

/// A swap, one with a warning, and one that fails: each line and its fields, once, and no text of the site.
#[test]
fn each_swap_is_told_from_its_beginning_to_its_end() {
    let site = site();
    let server = living(&site);
    let first = server.report["commit"].as_str().unwrap().to_owned();
    let second = brought(&site, &titled(WORD));
    let begun = line(&server, &["a new instance is made for it", &second]);
    assert!(begun.contains(" INFO "), "{begun}");
    assert_eq!(field(&begun, "served"), first);
    assert_eq!(field(&begun, "changed"), "site.toml");
    let done = swapped(&server, &second);
    assert!(done.contains(" INFO "), "{done}");
    assert_eq!(field(&done, "former"), first);
    assert_eq!(field(&done, "changed"), "site.toml");
    assert_eq!(field(&done, "index"), "updated");
    assert!(field(&done, "milliseconds").parse::<u64>().is_ok());
    assert!(field(&done, "fingerprint").starts_with("sha256:"));
    let ended = line(&server, &["the former instance has ended", &first]);
    assert!(ended.contains(" INFO "), "{ended}");
    assert_eq!(field(&ended, "unfinished"), "false");
    assert!(field(&ended, "milliseconds").parse::<u64>().is_ok());

    // What a start warns of is in the log, in one line.
    let mut nowhere = titled(WORD);
    let toml = nowhere.get_mut("site.toml").unwrap();
    toml.extend_from_slice(b"\n[menus]\nmain = [{ item = \"pages/nowhere\" }]\n");
    let third = brought(&site, &nowhere);
    let warned = line(
        &server,
        &[
            "WARN",
            &third,
            "a menu leads to something that is not there",
        ],
    );
    assert!(warned.contains("pages/nowhere"), "{warned}");
    assert!(!warned.contains("warning: "), "{warned}");
    swapped(&server, &third);

    // One with more mistakes than anybody reads.
    let mut wrong = site_toml(ONE);
    for number in 0..30 {
        let _ = write!(wrong, "\n[types.t{number}]\nnme = \"{WORD}\"\n");
    }
    let mut files = titled(WORD);
    files.insert("site.toml".to_owned(), wrong.into_bytes());
    let fourth = brought(&site, &files);
    let said = failed(&server, &fourth);
    assert!(
        said.contains(" WARN ") && !said.contains(" next="),
        "{said}"
    );
    assert_eq!(field(&said, "served"), third);
    assert_eq!(field(&said, "step"), "configuration");
    assert_ne!(field(&said, "reason"), "");
    let more = line(&server, &["there are more problems", &fourth]);
    let more: usize = field(&more, "more").parse().unwrap();
    assert!(more >= 10, "{more}");

    // It is looked at again and again, and told once.
    let looks = brought(&site, &files_with_post(&files));
    failed(&server, &looks);
    let log = server.log();
    let told = |commit: &str, what: &str| {
        let of = log
            .lines()
            .filter(|line| line.contains(&format!("commit={commit}")));
        of.filter(|line| line.contains(what)).count()
    };
    assert_eq!(told(&fourth, "is not in force"), 1, "{log}");
    assert_eq!(told(&fourth, "a problem of a file"), 20, "{log}");
    assert_eq!(told(&second, "the new instance serves"), 1, "{log}");
    assert!(!log.contains(WORD), "{log}");
    server.stop();
}

/// The same `files`, and a post.
fn files_with_post(files: &crate::broken::Files) -> crate::broken::Files {
    let mut files = files.clone();
    let post = "---\ntitle: New\nauthor: ana\nstatus: draft\n---\nNew\n";
    files.insert("content/posts/new.md".to_owned(), post.as_bytes().to_vec());
    files
}

/// Somebody who starts a server by hand sees that it serves an earlier commit, and what to do. The log has it as an error.
#[test]
fn a_start_on_an_earlier_commit_says_so() {
    let site = site();
    let server = living(&site);
    let former = server.report["commit"].as_str().unwrap().to_owned();
    let mut files = titled(WORD);
    files.insert("site.toml".to_owned(), b"titel = 1\n".to_vec());
    let newest = brought(&site, &files);
    failed(&server, &newest);
    server.stop();

    let (out, err) = (site.work.join("out"), site.work.join("err"));
    let all = ["serve", "--listen", "127.0.0.1:0", "--format", "human"];
    let mut command = whisper(&site, &all, &[]);
    let mut child = to_be_killed(&mut command, &site.work)
        .stdin(Stdio::null())
        .stdout(fs::File::create(&out).unwrap())
        .stderr(fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while !fs::read_to_string(&out).unwrap().contains("serving ") {
        assert!(
            began.elapsed().as_secs() < 60,
            "{}",
            fs::read_to_string(&err).unwrap()
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let said = fs::read_to_string(&err).unwrap();
    let warning = format!("warning: the newest commit {newest} is not served: ");
    let help = format!(
        "  = help: {former} is served, as before; correct the newest in another commit, and check that with `whisper \
         validate`\n"
    );
    assert!(said.contains(&warning) && said.contains(&help), "{said}");
    assert!(said.contains("site.toml:1:1"), "{said}");
    assert!(fs::read_to_string(&out).unwrap().contains(&former[..12]));

    let server = living(&site);
    assert_eq!(server.report["held_back"]["commit"], newest.as_str());
    let line = line(&server, &["ERROR", "the newest commit is not served"]);
    assert_eq!(field(&line, "commit"), newest);
    assert_eq!(field(&line, "served"), former);
    assert_eq!(field(&line, "step"), "configuration");
    server.stop();
}
