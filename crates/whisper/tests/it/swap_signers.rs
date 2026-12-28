//! Only a commit that the policy allows changes the configuration of a running server (specs/040-blue-green-swaps US4;
//! FR-002, SC-006).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use crate::living::{Way, bring, git, living, swapped, taken_up};
use crate::serving::Serving;
use crate::site_repository::{IDENTITIES, ONE, Site, identities, site_toml};

/// Gives the server's repository what the origin has, whoever signed it.
fn pull(site: &Site) {
    let origin = site.origin.display().to_string();
    git(site, &["pull", "--quiet", "--ff-only", &origin, "main"]);
}

/// Takes the origin back to `commit`.
fn back(site: &Site, commit: &str) {
    let reset = ["reset", "--quiet", "--hard", commit];
    site.git.run(&site.origin, &reset).unwrap();
}

fn titled(title: &str) -> String {
    site_toml(ONE).replace("Pulled", title)
}

/// How many instances were made.
fn made(server: &Serving) -> usize {
    server.log().matches("a new instance is made").count()
}

#[test]
fn no_part_of_the_configuration_changes_without_the_right() {
    let site = Site::new(ONE);
    let server = living(&site);
    let title = titled("Stolen");
    // The last gives whoever signs it the right to do so.
    let widened = identities(&[("ana", "administrator"), ("bo", "administrator")]);
    let parts: [(&str, &str); 5] = [
        ("site.toml", &title),
        ("settings/acme/shop.toml", "schema = 1\n"),
        ("extensions/acme/notes.txt", "x"),
        ("policy/roles.toml", "schema = 1\n"),
        (IDENTITIES, &widened),
    ];
    for (path, text) in parts {
        let files: [(&str, &[u8]); 1] = [(path, text.as_bytes())];
        let unsigned = |site: &Site| {
            let commit = site.git.commit(&site.origin, "main", &files, "unsigned");
            commit.unwrap().to_string()
        };
        for signer in [None, Some("stranger"), Some("bo")] {
            let commit = signer.map_or_else(
                || unsigned(&site),
                |name| site.commit_by(name, "main", &files),
            );
            pull(&site);
            server.log_with(&["a commit was refused", &format!("commit=\"{commit}\"")]);
            back(&site, &site.trusted);
        }
    }
    assert_eq!(made(&server), 0, "{}", server.log());
    assert!(server.get("/").text().contains("Pulled"));
    server.stop();
}

/// The policy of a commit decides about those after it, and the one that is in force decides about that commit.
#[test]
fn a_new_policy_decides_about_what_comes_after_it() {
    let site = Site::new(ONE);
    let server = living(&site);
    let policy = |bo: &str| identities(&[("ana", "administrator"), ("bo", bo)]);
    let widened = bring(
        &site,
        Way::GitPull,
        &[(IDENTITIES, policy("administrator").as_bytes())],
    );
    swapped(&server, &widened);
    let by_bo = |title: &str| {
        let title = titled(title);
        let commit = site.commit_by("bo", "main", &[("site.toml", title.as_bytes())]);
        pull(&site);
        commit
    };
    swapped(&server, &by_bo("By bo"));
    assert!(server.get("/").text().contains("By bo"));
    let narrowed = bring(
        &site,
        Way::GitPull,
        &[(IDENTITIES, policy("author").as_bytes())],
    );
    swapped(&server, &narrowed);
    let refused = by_bo("Again by bo");
    server.log_with(&["a commit was refused", &format!("commit=\"{refused}\"")]);
    assert!(server.get("/").text().contains("By bo"));
    back(&site, &narrowed);
    // What such a person may still do is taken up without another instance.
    let before = made(&server);
    let text = "---\ntitle: One\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\n";
    let content = site.commit_by("bo", "main", &[("content/posts/one.md", text.as_bytes())]);
    pull(&site);
    taken_up(&server, &content);
    assert_eq!(made(&server), before);
    server.stop();
}

/// An instance is made of the commit that was verified, wherever the branch goes meanwhile.
#[test]
fn a_branch_that_moves_meanwhile_changes_nothing() {
    let site = Site::new(ONE);
    let server = living(&site);
    for number in 0..5 {
        let title = format!("Good {number}");
        let good = bring(
            &site,
            Way::GitPull,
            &[("site.toml", titled(&title).as_bytes())],
        );
        server.log_when(|log| {
            let of_it =
                |line: &str| line.contains(&good) && line.contains("a new instance is made");
            log.lines().any(of_it)
        });
        let bad = titled("Stolen");
        let files: [(&str, &[u8]); 1] = [("site.toml", bad.as_bytes())];
        let bad = site.git.commit(&site.origin, "main", &files, "unsigned");
        let bad = bad.unwrap().to_string();
        pull(&site);
        swapped(&server, &good);
        server.log_with(&["a commit was refused", &format!("commit=\"{bad}\"")]);
        assert!(server.get("/").text().contains(&title));
        back(&site, &good);
    }
    server.stop();
}
