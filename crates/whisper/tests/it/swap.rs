//! A change of the configuration comes into force without a restart, as a whole
//! (specs/040-blue-green-swaps US1; FR-001, FR-003 to FR-006, FR-008).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;

use domain::extension::Need;

use crate::broken::{Files, brought, installed_as};
use crate::callers::SHOP;
use crate::extensions::acme;
use crate::living::{Way, bring, field, git, living, living_as, same, swapped, taken_up};
use crate::serving::Serving;
use crate::settings::{SHARED, TABLES, at, file, shop, site as with_plugin, write};
use crate::site_repository::{
    IDENTITIES, ONE, PEOPLE, Site, TWO, assert_status, identities, site_toml,
};
use crate::themes::{THEME, answering, configuration, shown};

const POST: &str = "content/posts/one.md";
const ADDRESS: &str = "/2026/01/02/one/";

fn post(title: &str) -> String {
    format!(
        "---\ntitle: {title}\nauthor: ana\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n"
    )
}

/// That `server` answers as one that starts now on what `site` has, in a folder `name` of its own.
fn as_started(site: &Site, server: &Serving, name: &str, more: &[&str]) {
    let all = [&["--site-dir", name, "--log", "info"][..], more].concat();
    let other = Serving::start(site, &all);
    let mut known = BTreeSet::from(["/", "/sitemap.xml", "/feed.xml", ADDRESS].map(str::to_owned));
    same((server, &other), &mut known, &[]);
    other.stop();
}

/// The file at `path` of the origin.
fn read(site: &Site, path: &str) -> String {
    fs::read_to_string(site.origin.join(path)).unwrap()
}

#[test]
fn each_part_comes_into_force_with_all_other_changes() {
    let site = Site::new(TWO);
    let one = |title: &str| post(title).into_bytes();
    site.commit("main", &[(POST, &one("First"))]);
    assert_status(&site.pull(&["--environment", "production"]), 0);
    let server = living_as(&site, "production");
    let title = read(&site, "site.toml").replace("Pulled", "Renamed");
    let more: Vec<_> = PEOPLE.iter().copied().chain([("cy", "author")]).collect();
    let roles = read(&site, "policy/roles.toml") + "\n# a comment\n";
    let changes: [(&str, String, &str); 5] = [
        ("site.toml", title, "site.toml"),
        // A signer and author, a grant, and settings of an extension that is not there.
        (IDENTITIES, identities(&more), "policy"),
        ("policy/roles.toml", roles, "policy"),
        (
            "settings/acme/shop.toml",
            "schema = 1\n".to_owned(),
            "settings",
        ),
        ("extensions/acme/notes.txt", "x".to_owned(), "extensions"),
    ];
    let mut former = server.report["commit"].as_str().unwrap().to_owned();
    for (number, (path, text, part)) in changes.iter().enumerate() {
        // Content before it, in it, and after it.
        site.commit("main", &[(POST, &one("Before"))]);
        let with = bring(
            &site,
            Way::GitPull,
            &[(POST, &one("With")), (path, text.as_bytes())],
        );
        let line = swapped(&server, &with);
        assert_eq!(field(&line, "changed"), *part, "{path}");
        assert_eq!(field(&line, "former"), former, "{path}");
        assert!(server.get(ADDRESS).text().contains("With"), "{path}");
        former = bring(&site, Way::GitPull, &[(POST, &one("After"))]);
        taken_up(&server, &former);
        as_started(
            &site,
            &server,
            &format!("fresh{number}"),
            &["--environment", "production"],
        );
    }
    assert!(server.get("/").text().contains("Renamed"));
    let log = server.log();
    let swaps = log.matches("the new instance serves the site").count();
    assert_eq!(swaps, changes.len(), "{log}");
    server.stop();
}

/// Several parts and several commits at once come with one new instance, also the settings of a plugin.
#[test]
fn several_parts_come_at_once() {
    let site = with_plugin(
        &[("acme/shop", &shop())],
        &[(SHARED, "currency = \"EUR\"\ndays = 14\n")],
    );
    let server = living(&site);
    write(&site, &[(SHARED, "currency = \"EUR\"\ndays = 15\n")]);
    let settings = read(&site, "site.toml");
    let title = settings.replacen("title = \"", "title = \"New ", 1);
    assert_ne!(title, settings);
    let text = post("One");
    let files: [(&str, &[u8]); 2] = [("site.toml", title.as_bytes()), (POST, text.as_bytes())];
    let commit = bring(&site, Way::GitPull, &files);
    let line = swapped(&server, &commit);
    assert_eq!(field(&line, "changed"), "site.toml, settings");
    assert_eq!(server.get(ADDRESS).status, 200);
    assert!(server.get("/").text().contains("New "));
    as_started(&site, &server, "fresh", &[]);
    // The plugin of the new instance has the new value.
    let _ = server.get(&format!("{SHOP}look"));
    server.log_when(|log| log.contains("days=15"));
    server.stop();
}

/// What another environment's branch changes is its own business.
#[test]
fn the_configuration_of_another_environment_is_not_this_one_s() {
    let site = Site::new(TWO);
    let server = living_as(&site, "production");
    let title = site_toml(TWO).replace("Pulled", "Renamed");
    // From a branch of no environment: the server rightly tells of new commits on the remote's other ones.
    let origin = site.origin.display().to_string();
    git(
        &site,
        &["push", "--quiet", &origin, "staging:refs/heads/proposed"],
    );
    let staging = site.commit("proposed", &[("site.toml", title.as_bytes())]);
    git(&site, &["fetch", "--quiet", &origin, "proposed"]);
    git(&site, &["update-ref", "refs/heads/staging", &staging]);
    let commit = bring(&site, Way::GitPull, &[(POST, post("One").as_bytes())]);
    taken_up(&server, &commit);
    let log = server.log();
    assert!(
        !log.contains("a new instance") && !log.contains(&staging),
        "{log}"
    );
    server.stop();
}

/// A commit can give the environment another branch: then what that has is served, and followed.
#[test]
fn an_environment_goes_to_another_branch() {
    let site = Site::new(TWO);
    let server = living_as(&site, "production");
    let moved = site_toml(TWO).replace("production = \"main\"", "production = \"live\"");
    assert_ne!(moved, site_toml(TWO));
    let commit = bring(&site, Way::GitPull, &[("site.toml", moved.as_bytes())]);
    // The branch is not there yet.
    let said = format!("commit={commit}");
    let of = |line: &str| line.contains(&said) && line.contains("is not in force");
    let log = server.log_when(|log| log.lines().any(of));
    let line = log.lines().find(|line| of(line)).unwrap();
    assert_eq!(field(line, "step"), "repository", "{line}");
    assert_eq!(server.get("/").status, 200);
    git(&site, &["branch", "live", "main"]);
    swapped(&server, &commit);
    // From now on it is that branch that counts.
    let repository = site.repository();
    git(&site, &["checkout", "--quiet", "live"]);
    let signer = crate::site_repository::signer("ana");
    let text = post("Live");
    let files: [(&str, &[u8]); 1] = [(POST, text.as_bytes())];
    let there = site
        .git
        .commit_signed(&repository, "live", &files, "live", &signer);
    taken_up(&server, &there.unwrap().to_string());
    assert!(server.get(ADDRESS).text().contains("Live"));
    server.stop();
}

/// Other addresses hold from the swap on, for the pages, the sitemap, and the feeds, and the former ones lead to them.
#[test]
fn other_addresses_and_redirects_hold_at_once() {
    let site = Site::new(ONE);
    let about = "---\ntitle: About\nauthor: ana\nstatus: published\n---\nHi\n";
    let text = post("One");
    site.commit(
        "main",
        &[
            (POST, text.as_bytes()),
            ("content/pages/about.md", about.as_bytes()),
        ],
    );
    let server = living(&site);
    let toml = site_toml(ONE).replace("localhost:8080/", "localhost:9090/blog/");
    let steps = [
        site_toml(ONE) + "\n[permalinks]\nposts = \"/{slug}/\"\n",
        site_toml(ONE) + "\n[[redirects]]\nfrom = \"/old/\"\nto = \"/about/\"\n",
        toml,
    ];
    let at = [
        ("/one/", 200),
        ("/old/", 301),
        ("/blog/2026/01/02/one/", 200),
    ];
    for (number, (toml, (address, status))) in steps.iter().zip(at).enumerate() {
        assert_eq!(server.get(address).status, 404, "{address}");
        let commit = bring(&site, Way::GitPull, &[("site.toml", toml.as_bytes())]);
        swapped(&server, &commit);
        assert_eq!(server.get(address).status, status, "{address}");
        as_started(&site, &server, &format!("fresh{number}"), &[]);
    }
    server.stop();
}

/// What `folder` of the origin of `site` has.
fn files_in(site: &Site, folder: &str) -> Files {
    let list = site.git.run(&site.origin, &["ls-files", folder]).unwrap();
    let paths = list.lines().map(str::to_owned);
    paths
        .map(|path| {
            let bytes = fs::read(site.origin.join(&path)).unwrap();
            (path, bytes)
        })
        .collect()
}

/// A plugin and a theme are installed, updated, and removed by commits.
#[test]
fn extensions_come_change_and_go() {
    let site = shown(None, &[]);
    let server = living(&site);
    let look = format!("{SHOP}look");
    assert_eq!(server.get(&look).status, 404);
    let mut number = 0;
    let mut bring_all = |files: &Files| {
        let commit = brought(&site, files);
        swapped(&server, &commit);
        number += 1;
        as_started(&site, &server, &format!("fresh{number}"), &[]);
    };
    // Both, with their rights, as another site has them.
    let packages = [("acme/shop", &shop()), (THEME, &answering())];
    let other = shown(Some(THEME), &packages);
    let mut files = files_in(&other, "extensions");
    files.extend(files_in(&other, "policy"));
    files.insert(SHARED.to_owned(), file("currency = \"EUR\"\n").into_bytes());
    files.insert(
        "site.toml".to_owned(),
        read(&other, "site.toml").into_bytes(),
    );
    bring_all(&files);
    assert_ne!(server.get(&look).status, 404);
    assert!(server.get("/").text().contains("GET home"));
    // Other versions of them.
    let newer = at("acme/shop", "1.1.0", TABLES, Need::Required, &["days"]);
    let mut files = installed_as("acme/shop", &newer);
    let theme = answering().with("templates/page.html", b"<!DOCTYPE html>\n<p>Other</p>\n");
    files.extend(installed_as(
        THEME,
        &theme.sealed().signed(&acme()).unwrap(),
    ));
    bring_all(&files);
    assert!(server.get("/").text().contains("Other"));
    assert!(server.log().contains("version=1.1.0"));
    // And none of them. Their settings go with them.
    let remove = ["rm", "-r", "--quiet", "extensions", "settings"];
    site.git
        .run(&site.origin, &["reset", "--quiet", "--hard"])
        .unwrap();
    site.git.run(&site.origin, &remove).unwrap();
    bring_all(&Files::from([(
        "site.toml".to_owned(),
        configuration(None).into_bytes(),
    )]));
    assert_eq!(server.get(&look).status, 404);
    assert!(!server.get("/").text().contains("Other"));
    server.stop();
}

/// If the newest commit of that branch is one that nobody may add, the one before it is served, and the log says so.
#[test]
fn a_refused_commit_of_another_branch_is_not_served() {
    let site = Site::new(TWO);
    let server = living_as(&site, "production");
    let moved = site_toml(TWO).replace("production = \"main\"", "production = \"live\"");
    let commit = site.commit("main", &[("site.toml", moved.as_bytes())]);
    let at_origin = |arguments: &[&str]| site.git.run(&site.origin, arguments).unwrap();
    at_origin(&["branch", "live", "main"]);
    let title = moved.replace("Pulled", "Unsigned");
    let files: [(&str, &[u8]); 1] = [("site.toml", title.as_bytes())];
    let unsigned = site.git.commit(&site.origin, "live", &files, "unsigned");
    let unsigned = unsigned.unwrap().to_string();
    let origin = site.origin.display().to_string();
    git(&site, &["fetch", "--quiet", &origin, "live"]);
    git(&site, &["update-ref", "refs/heads/live", &unsigned]);
    git(&site, &["update-ref", "refs/heads/main", &commit]);
    swapped(&server, &commit);
    server.log_with(&["production (live)", "`whisper pull` tells more"]);
    assert!(server.get("/").text().contains("Pulled"));
    server.stop();
}
