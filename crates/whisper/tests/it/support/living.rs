//! Servers that keep in step with their repository, for the process tests (specs/039-live-content-updates).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Output;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{fs, thread};

use testkit::http::Reply;

use crate::callers::call;
use crate::crawling::crawled;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, signer, site_toml};

/// How a commit comes to the repository of a server.
#[derive(Clone, Copy, Debug)]
pub enum Way {
    WhisperPull,
    GitPull,
    GitCommit,
}

/// Starts a server that looks at its repository each fifth of a second, and logs what it takes up.
pub fn living(site: &Site) -> Serving {
    Serving::start(site, &["--log", "info", "--minute", "200"])
}

/// The same for one `environment` of several.
pub fn living_as(site: &Site, environment: &str) -> Serving {
    let all = [
        "--environment",
        environment,
        "--log",
        "info",
        "--minute",
        "200",
    ];
    Serving::start(site, &all)
}

/// A new server of what `site` has now at its origin, in a site directory `name` of its own.
pub fn fresh(site: &Site, name: &str) -> Serving {
    Serving::start(site, &["--site-dir", name, "--log", "info"])
}

/// Gives what is at `from` the name `to`. Windows denies that for a folder while a file in it is open, so it is
/// tried again for some seconds.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn moved(from: &Path, to: &Path) {
    let began = Instant::now();
    let mut result = fs::rename(from, to);
    while result.is_err() && began.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(5));
        result = fs::rename(from, to);
    }
    result.unwrap();
}

/// Runs `git` in the repository of the server of `site`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn git(site: &Site, arguments: &[&str]) -> String {
    site.git.run(&site.repository(), arguments).unwrap()
}

/// Commits `files` and brings the commit to the repository of the server, by hand on its machine: the server itself is
/// not told. The origin has it too.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn bring(site: &Site, way: Way, files: &[(&str, &[u8])]) -> String {
    let origin = site.origin.display().to_string();
    match way {
        Way::WhisperPull => {
            let commit = site.commit("main", files);
            let pulled: Output = site.pull(&[]);
            assert_status(&pulled, 0);
            commit
        }
        Way::GitPull => {
            let commit = site.commit("main", files);
            git(site, &["pull", "--quiet", "--ff-only", &origin, "main"]);
            commit
        }
        Way::GitCommit => {
            let repository = site.repository();
            let signer = signer("ana");
            let commit = site
                .git
                .commit_signed(&repository, "main", files, "change", &signer);
            let from = repository.display().to_string();
            for arguments in [
                &["fetch", "--quiet", &from, "main"][..],
                &["reset", "--quiet", "--hard", "FETCH_HEAD"],
            ] {
                site.git.run(&site.origin, arguments).unwrap();
            }
            commit.unwrap().to_string()
        }
    }
}

/// The line in which `server` says that it took up `commit`, once it is there.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn taken_up(server: &Serving, commit: &str) -> String {
    let said = format!("commit={commit}");
    // Others can name the commit before: those who tell plugins do not wait for this line.
    let of_it = |line: &&str| line.contains(&said) && line.contains("a commit was taken up");
    let log = server.log_when(|log| log.lines().any(|line| of_it(&line)));
    let line = log.lines().find(of_it).map(str::to_owned);
    assert!(line.is_some(), "{commit} was not taken up: {log}");
    line.unwrap()
}

/// The line in which `server` says that a new instance serves `commit`, once it is there.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn swapped(server: &Serving, commit: &str) -> String {
    let said = format!("commit={commit}");
    let of_it =
        |line: &&str| line.contains(&said) && line.contains("the new instance serves the site");
    let log = server.log_when(|log| log.lines().any(|line| of_it(&line)));
    let line = log.lines().find(of_it).map(str::to_owned);
    assert!(line.is_some(), "no instance of {commit}: {log}");
    line.unwrap()
}

/// What `line` of the log has in `field`.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn field<'a>(line: &'a str, field: &str) -> &'a str {
    let (_, rest) = line.split_once(&format!(" {field}=")).unwrap();
    match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap(),
        None => rest.split(' ').next().unwrap(),
    }
}

/// The addresses on this site that `reply` leads to.
fn leads_to(reply: &Reply) -> Vec<String> {
    let markup = reply.header("content-type");
    if !markup.is_some_and(|kind| kind.starts_with("text/html")) {
        return Vec::new();
    }
    let text = reply.text();
    let found = [" href=\"", " src=\""].into_iter().flat_map(|name| {
        let after = text.split(name).skip(1);
        after.filter_map(|rest| rest.split('"').next().map(str::to_owned))
    });
    let clean = found.map(|to| to.replace("&amp;", "&").replace("&#x2f;", "/"));
    clean
        .filter(|to| to.starts_with('/') && !to.starts_with("//"))
        .map(|to| to.split('#').next().unwrap_or_default().to_owned())
        .collect()
}

/// Addresses, each with what a server answers there.
type Answered = Vec<(String, Reply)>;

/// How many requests at a time one server gets. One after the other, the thousands of them take too long on a slow
/// computer that also runs other tests.
const AT_ONCE: usize = 3;

/// What `ask` gives for each of `all`, in their order, asked [`AT_ONCE`].
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn asked<T: Sync, R: Send>(all: &[T], ask: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let part = all.len().div_ceil(AT_ONCE).max(1);
    thread::scope(|scope| {
        let ask = &ask;
        let parts = all.chunks(part);
        let parts: Vec<_> = parts
            .map(|part| scope.spawn(move || part.iter().map(ask).collect::<Vec<_>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|one| one.join().unwrap())
            .collect()
    })
}

/// What `server` answers at each of `addresses` and wherever its pages lead from there.
pub fn everything(server: &Serving, addresses: &BTreeSet<String>) -> Answered {
    let mut known = addresses.clone();
    let mut waiting: Vec<String> = known.iter().cloned().collect();
    let mut all = Vec::new();
    while !waiting.is_empty() {
        let replies = asked(&waiting, |address| {
            if address.starts_with("/sitemap") {
                crawled(server, address)
            } else {
                server.get(address)
            }
        });
        let new: Vec<String> = { replies.iter().flat_map(leads_to) }
            .filter(|to| known.insert(to.clone()))
            .collect();
        all.extend(waiting.into_iter().zip(replies));
        waiting = new;
    }
    all.sort_by(|(one, _), (other, _)| one.cmp(other));
    all
}

/// [`everything`] of `server` and of `other`, which are asked at the same time.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn of_both(
    (server, other): (&Serving, &Serving),
    addresses: &BTreeSet<String>,
) -> (Answered, Answered) {
    thread::scope(|scope| {
        let theirs = scope.spawn(|| everything(other, addresses));
        (everything(server, addresses), theirs.join().unwrap())
    })
}

/// That `server`, which has gone along with the commits, gives the answers of a server that was started on the last
/// one, at every address that either has now, and at all that were `known`; these are then all of them. Also that a
/// browser that kept what `before` has is told what changed, and only that.
pub fn same(
    (server, other): (&Serving, &Serving),
    known: &mut BTreeSet<String>,
    before: &[(String, Reply)],
) -> Answered {
    let (mut ours, mut theirs) = of_both((server, other), known);
    known.extend({ ours.iter().chain(&theirs) }.map(|(address, _)| address.clone()));
    // One of them led to an address that the other was not asked for.
    if ours.len() < known.len() || theirs.len() < known.len() {
        (ours, theirs) = of_both((server, other), known);
    }
    assert_eq!(ours.len(), theirs.len());
    for ((address, ours), (_, theirs)) in ours.iter().zip(&theirs) {
        let of = |reply: &Reply| {
            let mut headers = reply.headers.clone();
            headers.retain(|(name, _)| name != "date");
            (reply.status, headers)
        };
        assert_eq!(of(ours), of(theirs), "{address}");
        assert_eq!(ours.text(), theirs.text(), "{address}");
    }
    // Only what is there can be unchanged.
    let there: Vec<_> = { before.iter() }
        .filter(|(_, former)| former.status == 200)
        .filter_map(|(address, former)| former.header("etag").map(|tag| (address, former, tag)))
        .collect();
    let now = asked(&there, |(address, _, tag)| {
        let headers = [("If-None-Match", *tag)];
        call(server.address, "GET", address, &headers, b"").status
    });
    for ((address, former, _), now) in there.into_iter().zip(now) {
        let present = ours.iter().find(|(one, _)| one == address);
        let changed = present
            .is_none_or(|(_, reply)| (reply.status, &reply.body) != (former.status, &former.body));
        assert_eq!(now == 304, !changed, "{address}: {now}");
    }
    ours
}

/// Makes `count` commits, each of the files that `files` gives for its number, one after the other, and brings them to
/// the repository of the server of `site` without moving any branch there. [`go_to`] does that. Gives all of them.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn prepared(
    site: &Site,
    count: usize,
    files: impl Fn(usize) -> Vec<(String, String)>,
) -> Vec<String> {
    let first = site.head("main");
    let mut stream = format!("reset refs/heads/plain\nfrom {first}\n\n");
    for number in 0..count {
        let time = 1_791_000_000 + number;
        let _ = write!(
            stream,
            "commit refs/heads/plain\ncommitter F <f@example.com> {time} +0000\ndata 1\nc\n"
        );
        for (path, text) in files(number) {
            let _ = write!(
                stream,
                "M 100644 inline {path}\ndata {}\n{text}\n",
                text.len()
            );
        }
    }
    let at_origin = |arguments: &[&str]| site.git.run(&site.origin, arguments);
    // One of an earlier import is not where this one begins.
    let _ = at_origin(&["update-ref", "-d", "refs/heads/plain"]);
    site.import(&stream);
    let range = format!("{first}..main");
    let log = at_origin(&["log", "--reverse", "--format=%H", &range]).unwrap();
    let origin = site.origin.display().to_string();
    git(site, &["fetch", "--quiet", &origin, "main"]);
    at_origin(&["update-ref", "refs/heads/main", &first]).unwrap();
    log.lines().map(str::to_owned).collect()
}

/// Moves the branch `main` of `site` to the [`prepared`] `commit`, in both repositories.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn go_to(site: &Site, commit: &str) {
    let update = ["update-ref", "refs/heads/main", commit];
    site.git.run(&site.origin, &update).unwrap();
    git(site, &update);
    #[cfg(unix)]
    if let Some(machine) = crate::machine::Machine::reference() {
        machine.go_to(commit);
    }
}

/// What the log says of a commit that is not served: while the server runs, and after a start on an earlier one.
const NOT_SERVED: [&str; 2] = ["is not in force", "the newest commit is not served"];

/// The line in which `server` says that `commit` is not in force, once it is there.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn failed(server: &Serving, commit: &str) -> String {
    let said = format!("commit={commit}");
    let of_it =
        |line: &&str| line.contains(&said) && NOT_SERVED.iter().any(|text| line.contains(text));
    let log = server.log_when(|log| log.lines().any(|line| of_it(&line)));
    let line = log.lines().find(of_it).map(str::to_owned);
    assert!(line.is_some(), "{commit} did not fail: {log}");
    line.unwrap()
}

/// The versions that `text` names, as `v` and a number at a time, each once.
pub fn versions(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> = text
        .split(|sign: char| !sign.is_ascii_alphanumeric())
        .filter(|word| {
            let number = word.strip_prefix("version");
            number.is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// How the servers here are started. Their log does not have each request.
pub const QUIETLY: [&str; 4] = ["--log", "info,adapter_http=warn", "--minute", "20"];

/// Says that it is done once it is dropped, also if a test fails.
pub struct Done<'a>(pub &'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Settings that limit no visitor.
const UNLIMITED: &str = "\n[rate_limit]\nrequests_per_minute = 1000000\nburst = 1000000\n";

/// The settings of the site with this title and more.
pub fn titled(title: &str, more: &str) -> (String, String) {
    let toml = site_toml(ONE).replace("Pulled", title);
    ("site.toml".to_owned(), format!("{toml}{UNLIMITED}{more}"))
}
