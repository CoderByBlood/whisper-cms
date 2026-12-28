//! What the policy refuses is never served, however it came to the repository of a running server, and the log says why
//! (specs/039-live-content-updates US3; FR-009, FR-012, SC-005).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use crate::living::{Way, bring, git, living, living_as, taken_up};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, TWO, assert_status, signer};

const REFUSED: &str = "a commit was refused";
const POST: &str = "/2026/01/02/bad/";

fn post(title: &str) -> String {
    format!(
        "---\ntitle: {title}\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n"
    )
}

/// What the server of `site` has at its branch `main`.
fn head(site: &Site) -> String {
    site.git
        .head(&site.repository(), "main")
        .unwrap()
        .to_string()
}

/// Brings what the origin has to the server's repository by `git pull`, which verifies nothing.
fn pull(site: &Site) {
    let origin = site.origin.display().to_string();
    git(site, &["pull", "--quiet", "--ff-only", &origin, "main"]);
}

/// The lines of the log that say `what`.
fn lines(server: &Serving, what: &str) -> Vec<String> {
    let log = server.log();
    let lines = log.lines().filter(|line| line.contains(what));
    lines.map(str::to_owned).collect()
}

#[test]
fn each_sort_of_refusal_is_named_and_undone_and_never_served() {
    let site = Site::new(ONE);
    let server = living(&site);
    let bad = post("Bad");
    let files: &[(&str, &[u8])] = &[("content/posts/bad.md", bad.as_bytes())];
    let forbidden: &[(&str, &[u8])] = &[files[0], ("policy/roles.toml", b"x")];
    let unsigned = |site: &Site| {
        let commit = site.git.commit(&site.origin, "main", files, "unsigned");
        commit.unwrap().to_string()
    };
    let wrong = |site: &Site| {
        unsigned(site);
        let other = signer("ana").sign("git", b"another commit").unwrap();
        let commit = site.git.with_signature(&site.origin, "main", &other);
        commit.unwrap().to_string()
    };
    let refusals: [(String, &str); 5] = [
        (unsigned(&site), "it is not signed"),
        (
            undone(&site, wrong),
            "its signature is not valid for its content",
        ),
        (
            undone(&site, |site| site.commit_by("stranger", "main", files)),
            "belongs to no admin in the policy",
        ),
        (
            undone(&site, |site| site.commit_by("old", "main", files)),
            "admin:old is disabled",
        ),
        (
            undone(&site, |site| site.commit_by("bo", "main", forbidden)),
            "policy/roles.toml",
        ),
    ];
    let origin = site.origin.display().to_string();
    for (commit, reason) in &refusals {
        git(&site, &["fetch", "--quiet", &origin, commit]);
        git(&site, &["reset", "--quiet", "--hard", commit]);
        let log = server.log_when(|_| {
            let mut lines = lines(&server, REFUSED).into_iter();
            lines.any(|line| line.contains(commit))
        });
        let line = log
            .lines()
            .find(|line| line.contains(REFUSED) && line.contains(commit));
        let line = line.unwrap();
        assert!(line.contains(reason), "{line}");
        assert!(
            line.contains("WARN") && line.contains("environment=production"),
            "{line}"
        );
        // The branch and the files are again those of the last verified commit.
        assert_eq!(head(&site), site.trusted);
        let copy = site.repository().join("content/posts/bad.md");
        assert!(!fs::exists(copy).unwrap(), "{reason}");
        assert_eq!(server.get(POST).status, 404, "{reason}");
    }
    assert_eq!(lines(&server, REFUSED).len(), refusals.len());
    assert_eq!(lines(&server, "taken up").len(), 0, "{}", server.log());

    // The same again is not told again, and what is repaired is served.
    git(&site, &["reset", "--quiet", "--hard", &refusals[0].0]);
    // The branch is back first, then the files, and last the record of the update is gone.
    let left =
        ["content/posts/bad.md", ".git/whisper/checkout"].map(|at| site.repository().join(at));
    let is_undone = || head(&site) == site.trusted && !left.iter().any(|path| path.exists());
    let log = server.log_when(|_| is_undone());
    assert!(is_undone(), "{log}");
    site.git
        .run(&site.origin, &["reset", "--quiet", "--hard", &site.trusted])
        .unwrap();
    let repaired = bring(&site, Way::GitPull, files);
    taken_up(&server, &repaired);
    assert_eq!(server.get(POST).status, 200);
    assert_eq!(lines(&server, REFUSED).len(), refusals.len());
    server.stop();
}

/// What `commit` makes at the origin of `site` after the trusted commit, instead of what is there.
fn undone(site: &Site, commit: impl Fn(&Site) -> String) -> String {
    let back = ["reset", "--quiet", "--hard", &site.trusted];
    site.git.run(&site.origin, &back).unwrap();
    commit(site)
}

/// Verified, refused, and verified again: the state before the refused commit is served.
#[test]
fn the_last_state_before_a_refused_commit_is_served() {
    let site = Site::new(ONE);
    let server = living(&site);
    let good = site.commit(
        "main",
        &[("content/posts/good.md", post("Good").as_bytes())],
    );
    let bad = post("Bad");
    let files: &[(&str, &[u8])] = &[("content/posts/bad.md", bad.as_bytes())];
    let refused = site
        .git
        .commit(&site.origin, "main", files, "unsigned")
        .unwrap();
    site.commit(
        "main",
        &[("content/posts/after.md", post("After").as_bytes())],
    );
    pull(&site);
    taken_up(&server, &good);
    let line = server.log_with(&[REFUSED, refused.as_str()]);
    assert!(line.contains("it is not signed"), "{line}");
    assert_eq!(head(&site), good);
    let status = |name: &str| server.get(&format!("/2026/01/02/{name}/")).status;
    assert_eq!(
        (status("good"), status("bad"), status("after")),
        (200, 404, 404)
    );
}

/// `whisper pull` does not take a rewritten history, and neither does the server when somebody resets the branch to it.
/// It never goes back to an earlier commit, and stays as it is without its branch.
#[test]
fn what_is_served_stays_when_the_branch_goes_elsewhere() {
    let site = Site::new(TWO);
    let first = post("Good");
    let files: &[(&str, &[u8])] = &[("content/posts/good.md", first.as_bytes())];
    let before = site.commit("main", files);
    let aside = post("Aside");
    let staging = site.commit("staging", &[("content/posts/aside.md", aside.as_bytes())]);
    assert_status(&site.pull(&["--environment", "production"]), 0);
    let server = living_as(&site, "production");
    let seen = |what: &str| {
        let log = server.log_with(&[what]);
        let line = log.lines().find(|line| line.contains(what)).unwrap();
        assert!(line.contains(&format!("served={before}")), "{line}");
        assert_eq!(server.get("/2026/01/02/good/").status, 200);
        line.to_owned()
    };

    git(&site, &["reset", "--quiet", "--hard", &site.trusted]);
    let line = seen("the branch is behind what is served");
    assert!(line.contains(&format!("commit={}", site.trusted)), "{line}");

    let bad = post("Bad");
    let bad: &[(&str, &[u8])] = &[("content/posts/bad.md", bad.as_bytes())];
    let other = undone(&site, |site| site.commit("main", bad));
    // `whisper pull` leaves the branch where it was, and so does nothing that the server could see.
    assert_status(&site.pull(&["--environment", "production"]), 65);
    let origin = site.origin.display().to_string();
    git(&site, &["fetch", "--quiet", &origin, "main"]);
    git(&site, &["reset", "--quiet", "--hard", &other]);
    let log = server.log_with(&[REFUSED, &format!("commit={other}")]);
    let line = { log.lines() }.find(|line| line.contains(REFUSED));
    assert!(line.unwrap().contains("does not descend from"), "{line:?}");
    assert_eq!(head(&site), before);

    // The history of another environment is verified, but it is not what goes on from here.
    git(&site, &["reset", "--quiet", "--hard", &staging]);
    let line = seen("the history of the branch was rewritten");
    assert!(line.contains(&format!("commit={staging}")), "{line}");
    assert_eq!(server.get(POST).status, 404);

    git(&site, &["checkout", "--quiet", "--detach"]);
    git(&site, &["branch", "--quiet", "--delete", "--force", "main"]);
    seen("the branch is gone");

    // A start serves what the branch has, as the log said.
    git(&site, &["branch", "main", &staging]);
    git(&site, &["checkout", "--quiet", "--force", "main"]);
    server.stop();
    let server = living_as(&site, "production");
    assert_eq!(server.report["commit"], staging);
    assert_eq!(server.get("/2026/01/02/aside/").status, 200);
}

/// Another environment holds nothing up, and files that somebody changed by hand stay.
#[test]
fn other_troubles_are_told_and_the_content_is_served() {
    let site = Site::new(TWO);
    let server = living_as(&site, "production");
    let bad = post("Bad");
    let files: &[(&str, &[u8])] = &[("content/posts/bad.md", bad.as_bytes())];
    let refused = site
        .git
        .commit(&site.origin, "staging", files, "unsigned")
        .unwrap();
    let origin = site.origin.display().to_string();
    git(&site, &["fetch", "--quiet", &origin, "staging"]);
    git(
        &site,
        &["update-ref", "refs/heads/staging", refused.as_str()],
    );
    let by_hand = site.repository().join("index.md");
    fs::write(&by_hand, "by hand\n").unwrap();
    git(&site, &["fetch", "--quiet", &origin, "main"]);
    let next = site.commit("main", &[files[0], ("index.md", b"another\n")]);
    git(&site, &["fetch", "--quiet", &origin, "main"]);
    git(&site, &["update-ref", "refs/heads/main", &next]);
    taken_up(&server, &next);
    assert_eq!(server.get(POST).status, 200);
    let log = server.log_with(&["environment=staging", "working copy stay as they are"]);
    let line = log
        .lines()
        .find(|line| line.contains("environment=staging"))
        .unwrap();
    assert!(
        line.contains(REFUSED) && line.contains(refused.as_str()),
        "{line}"
    );
    assert_eq!(fs::read_to_string(&by_hand).unwrap(), "by hand\n");
    server.stop();
}
