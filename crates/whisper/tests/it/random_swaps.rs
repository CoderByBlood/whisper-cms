//! Random commits that change content and configuration lead a running server to the answers of one that is started on
//! the last of them (specs/040-blue-green-swaps SC-001). `random_swaps_functional` has a thousand such sequences.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;

use testkit::http::Reply;

use crate::living::{everything, git, prepared};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};

/// Numbers that look random, the same each time (`SplitMix64`).
struct Random(u64);

impl Random {
    /// One below `end`.
    fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % end
    }
}

/// The settings that a random commit gives the site.
fn settings(random: &mut Random) -> String {
    let title = format!("Title {}", random.below(5));
    let mut toml = site_toml(ONE).replace("Pulled", &title);
    let permalinks = [
        "",
        "posts = \"/{slug}/\"\n",
        "posts = \"/{year}/{slug}/\"\n",
    ];
    let shape = permalinks
        .iter()
        .cycle()
        .nth(usize::try_from(random.below(3)).unwrap());
    let shape = shape.unwrap();
    let each = 1 + random.below(3);
    let _ = write!(toml, "\n[permalinks]\nper_page = {each}\n{shape}");
    if random.below(2) == 0 {
        toml += "\n[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n";
    }
    if random.below(2) == 0 {
        let _ = write!(toml, "\n[feeds]\nentries = {}\n", 1 + random.below(3));
    }
    if random.below(2) == 0 {
        toml += "\n[types.recipes]\nname = \"Recipes\"\n";
    }
    toml + "\n[rate_limit]\nrequests_per_minute = 1000000\nburst = 1000000\n"
}

/// The files of one random commit.
fn commit(random: &mut Random) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = Vec::new();
    for _ in 0..=random.below(3) {
        let number = random.below(4);
        let version = random.below(1_000);
        let (path, text) = match random.below(5) {
            0 | 1 => ("site.toml".to_owned(), settings(random)),
            2 | 3 => {
                let status = ["published", "published", "draft"];
                let status = status.get(usize::try_from(random.below(3)).unwrap());
                let text = format!(
                    "---\ntitle: Post {number} v{version}\nauthor: ana\nstatus: {}\n\
                     date: 2026-0{}-02T00:00:00Z\ntags: [t{}]\n---\nIt is v{version}.\n",
                    status.unwrap(),
                    1 + random.below(3),
                    random.below(2)
                );
                (format!("content/posts/p{number}.md"), text)
            }
            _ => {
                let text = format!(
                    "---\ntitle: About v{version}\nauthor: ana\nstatus: published\n---\nHi\n"
                );
                ("content/pages/about.md".to_owned(), text)
            }
        };
        files.retain(|(known, _)| *known != path);
        files.push((path, text));
    }
    files
}

/// What `server` answers at each of the `known` addresses and wherever they lead, without the time.
fn answers(server: &Serving, known: &BTreeSet<String>) -> Vec<(String, u16, String, String)> {
    let of = |(address, reply): (String, Reply)| {
        let mut headers = reply.headers.clone();
        headers.retain(|(name, _)| name != "date");
        (address, reply.status, format!("{headers:?}"), reply.text())
    };
    everything(server, known).into_iter().map(of).collect()
}

/// Lets a server of one site go along with `sequences` of commits, and compares it after each.
pub fn go_along(seed: u64, sequences: usize) {
    let mut random = Random(seed);
    let site = Site::new(ONE);
    assert_status(&site.pull(&[]), 0);
    // How many commits each sequence has.
    let lengths: Vec<usize> = (0..sequences)
        .map(|_| 1 + usize::try_from(random.below(3)).unwrap())
        .collect();
    let all: usize = lengths.iter().sum();
    let mut files: Vec<_> = (0..all).map(|_| commit(&mut random)).collect();
    // Terms that every post may have, from the first on, and tags.
    let terms =
        "[[terms]]\npath = \"t0\"\nname = \"T0\"\n\n[[terms]]\npath = \"t1\"\nname = \"T1\"\n";
    let tags = ("content/taxonomies/tags.toml".to_owned(), terms.to_owned());
    files.first_mut().unwrap().push(tags);
    let commits = prepared(&site, all, |number| files.get(number).unwrap().clone());
    let server = Serving::start(
        &site,
        &["--log", "info,adapter_http=warn", "--minute", "20"],
    );
    // The other one has a copy of the repository, which finds each commit in the first, and never an index.
    let other = site.work.join("other");
    fs::create_dir(&other).unwrap();
    let from = site.repository().display().to_string();
    let to = other.join("repository").display().to_string();
    git(
        &site,
        &["clone", "--quiet", "--shared", "--no-checkout", &from, &to],
    );
    let known = [
        "/",
        "/old/",
        "/about/",
        "/sitemap.xml",
        "/feed.xml",
        "/recipes/",
        "/nothing/",
    ];
    let mut known = BTreeSet::from(known.map(str::to_owned));
    let mut commits = commits.iter();
    for length in lengths {
        let mut last = "";
        for commit in commits.by_ref().take(length) {
            // Only the server looks at it, so the origin need not have it.
            git(&site, &["update-ref", "refs/heads/main", commit]);
            last = commit;
        }
        let in_force = |line: &str| {
            let done = ["a commit was taken up", "the new instance serves the site"];
            line.contains(&format!("commit={last}")) && done.iter().any(|done| line.contains(done))
        };
        let log = server.log_when(|log| log.lines().rev().any(in_force));
        assert!(log.lines().any(in_force), "{last}: {log}");
        let there = other.join("repository");
        site.git
            .run(
                &there,
                &["checkout", "--quiet", "--force", "-B", "main", last],
            )
            .unwrap();
        if other.join("index").exists() {
            fs::remove_dir_all(other.join("index")).unwrap();
        }
        let _ = fs::remove_dir_all(other.join("ops"));
        let started = Serving::start(&site, &["--site-dir", "other"]);
        assert_eq!(started.report.get("commit").unwrap(), last);
        let (ours, theirs) = (answers(&server, &known), answers(&started, &known));
        assert_eq!(ours, theirs, "seed {seed}, {last}");
        known.extend(ours.into_iter().map(|(address, ..)| address));
        // Its fingerprint too.
        let print = started
            .report
            .get("fingerprint")
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        let log = server.log();
        let line = log.lines().rev().find(|line| in_force(line)).unwrap();
        assert!(line.contains(&print), "{line}, {print}");
        started.kill();
    }
    let log = server.log();
    let swaps = log.matches("the new instance serves the site").count();
    let taken = log.matches("a commit was taken up").count();
    println!("{sequences} sequences: {swaps} swaps, and {taken} times content alone");
    assert!(swaps > 0 && !log.contains("is not in force"), "{log}");
    server.stop();
}

#[test]
fn a_few_sequences_lead_to_the_answers_of_a_start() {
    go_along(7, 4);
}
