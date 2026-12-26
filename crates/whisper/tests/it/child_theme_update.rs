//! A site takes a new version of a parent theme, and keeps what its child changed (specs/033-child-themes US2,
//! SC-008).

use serde_json::json;
use testkit::packages::Package;

use crate::child::{CHILD, child, show, validated};
use crate::default_theme::{DEFAULT, VERSION, packaged, shown_by_default, test_site};
use crate::extension_load::commit;
use crate::extensions::{Shop, acme, contents};
use crate::serving::Serving;
use crate::site_repository::assert_status;
use crate::themes::THEME;

/// A site whose child of the default theme has a footer and a page for one category of its own.
fn changed() -> Package {
    child("")
        .with("templates/parts/footer.html", b"<footer>Ours</footer>\n")
        .with(
            "templates/category-boats.html",
            b"{% extends \"layout\" %}{% block main %}All boats{% endblock %}",
        )
}

/// What the owner of a site is told of its child when everything is well.
#[test]
fn a_check_lists_what_the_child_overrides_and_adds() {
    let site = shown_by_default(&test_site());
    show(&site, changed());
    let (words, report) = validated(&site, 0);
    let lines = format!(
        "acme/harbour 0.1.0, with its parent {DEFAULT} {VERSION}\n  \
                 overrides templates/parts/footer.html\n  adds      templates/category-boats.html\n"
    );
    assert!(words.contains(&lines), "{words}");
    assert_eq!(
        report["children"],
        json!([{
            "id": CHILD,
            "version": "0.1.0",
            "parent": { "id": DEFAULT, "version": VERSION },
            "overrides": ["templates/parts/footer.html"],
            "adds": ["templates/category-boats.html"],
        }])
    );
}

/// The default theme under a name of the publisher whose key the tests have, in the version `version`, with
/// `page` as its template for pages.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
fn ground(version: &str, page: &str) -> Package {
    let named = packaged().manifest_with(DEFAULT, "acme/ground");
    let named = named.manifest_with(
        &format!("version = \"{VERSION}\""),
        &format!("version = \"{version}\""),
    );
    let changed = named.with("templates/page.html", page.as_bytes());
    changed.signed(&acme()).unwrap()
}

#[test]
fn a_new_parent_brings_its_changes_and_the_child_keeps_its_own() {
    let site = shown_by_default(&test_site());
    let page = String::from_utf8(packaged().files()["templates/page.html"].clone()).unwrap();
    commit(&site, "acme/ground", &ground("0.1.0", &page));
    let grants = "schema = 1\nkind = \"grants\"\n\n[grants.\"acme/ground\"]\n\
                  capabilities = [\"log\", \"read-content\"]\n";
    site.commit("main", &[("policy/ground.toml", grants.as_bytes())]);
    show(&site, changed().manifest_with(DEFAULT, "acme/ground"));
    let shown = |version: &str| {
        let server = Serving::start(&site, &[]);
        assert_eq!(
            server.report["theme"]["parent"],
            json!({ "id": "acme/ground", "version": version })
        );
        let page = server.get("/about/team/").text();
        assert!(page.contains("<footer>Ours</footer>"), "{page}");
        assert!(server.get("/category/boats/").text().contains("All boats"));
        page
    };
    assert!(!shown("0.1.0").contains("<p>New</p>"));
    let newer = page.replace("{% include", "<p>New</p>{% include");
    commit(&site, "acme/ground", &ground("0.1.1", &newer));
    assert_status(&site.pull(&[]), 0);
    assert!(shown("0.1.1").contains("<p>New</p>"));
}

/// contracts/whisper-cli.md, *`whisper extension install`, `whisper theme add`*.
#[test]
fn an_install_refuses_a_parent_and_names_what_a_child_still_needs() {
    let shop = Shop::new();
    let install = |folder: &str, more: &[&str], status| {
        let args = [&["install", folder, "--site", "site/repository"], more].concat();
        (shop.run(&args, status), shop.report(&args, status))
    };
    let plain = |version: &str| Package::theme(THEME, version).signed(&acme()).unwrap();
    let harbour = |versions: &str| {
        let child = Package::child(CHILD, "0.1.0", (THEME, versions));
        child.signed(&acme()).unwrap()
    };
    let own = shop.offer("harbour", &harbour("^1"));
    let ((_, notice), _) = install(&own, &[], 0);
    assert!(
        notice.starts_with("notice[parent-needed]: the theme cannot be shown yet: "),
        "{notice}"
    );
    assert!(
        notice.contains("install a version of `acme/plain` that fits"),
        "{notice}"
    );
    let first = shop.offer("plain", &plain("1.0.0"));
    let ((_, silent), _) = install(&first, &[], 0);
    assert_eq!(silent, "");
    let before = contents(&shop.site());
    let second = shop.offer("plain2", &plain("2.0.0"));
    let ((_, words), report) = install(&second, &["--replace"], 1);
    assert!(words.contains("error[parent-version]"), "{words}");
    let way = "first install a version of `acme/harbour` that fits, or delete its folder";
    assert!(words.contains(way), "{words}");
    assert_eq!(report["reason"], "child-does-not-fit");
    let message = report["message"].as_str().unwrap();
    assert!(
        message.starts_with("`acme/harbour` would not work with acme/plain 2.0.0"),
        "{message}"
    );
    assert_eq!(contents(&shop.site()), before);
    // The child first, and then its parent.
    let newer = Package::child(CHILD, "0.2.0", (THEME, "^2"))
        .signed(&acme())
        .unwrap();
    let newer = shop.offer("harbour2", &newer);
    let ((_, notice), _) = install(&newer, &["--replace"], 0);
    assert!(notice.contains("notice[parent-needed]"), "{notice}");
    let ((_, silent), _) = install(&second, &["--replace"], 0);
    assert_eq!(silent, "");
}
