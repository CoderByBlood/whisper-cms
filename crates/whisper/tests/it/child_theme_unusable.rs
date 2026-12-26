//! A child theme whose parent cannot be used: the site is shown all the same (specs/033-child-themes
//! FR-020, SC-006).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use serde_json::json;
use testkit::packages::Package;

use crate::child::{CHILD, child, show, validated};
use crate::default_theme::{DEFAULT, shown_by_default, test_site};
use crate::extension_load::commit;
use crate::extensions::acme;
use crate::serving::Serving;
use crate::site_repository::Site;

/// What makes a pair unusable.
type Change = fn(&Site);

/// Shows a child that names `parent` in the versions `versions`.
fn naming(site: &Site, parent: &str, versions: &str) {
    show(site, Package::child(CHILD, "0.1.0", (parent, versions)));
}

/// Shows a child of `parent`, which is `package`.
fn below(site: &Site, id: &str, package: Package) {
    commit(site, id, &package.signed(&acme()).unwrap());
    naming(site, id, "^1");
}

#[test]
fn whatever_is_wrong_with_the_pair_visitors_are_shown_the_built_in_pages() {
    let cases: [(&str, Change); 9] = [
        ("parent-not-installed", |site| {
            naming(site, "acme/none", "^1");
        }),
        ("parent-version", |site| naming(site, DEFAULT, "^2")),
        ("parent-not-a-theme", |site| {
            below(site, "acme/tool", Package::plugin("acme/tool", "1.0.0"));
        }),
        ("parent-has-parent", |site| {
            let middle = Package::child("acme/middle", "1.0.0", (DEFAULT, "^0.1"));
            below(site, "acme/middle", middle);
        }),
        ("parent-refused", |site| {
            // One byte of the parent is another.
            let place = format!("extensions/{DEFAULT}/assets/site.css");
            site.commit("main", &[(&place, b"body { color: red }")]);
            show(site, child(""));
        }),
        ("case-differs", |site| {
            show(site, child("").with("assets/Site.css", b""));
        }),
        ("unknown-setting", |site| {
            show(site, child("[defaults]\nnothing = 1\n"));
        }),
        ("template-missing", |site| {
            let page = b"{% extends \"nowhere\" %}";
            show(site, child("").with("templates/page.html", page));
        }),
        ("template-missing", |site| {
            // The pages of the parent are made of a layout that this one takes away.
            let page = b"{% extends \"parent:nowhere\" %}";
            show(site, child("").with("templates/layout.html", page));
        }),
    ];
    for (code, change) in cases {
        let site = shown_by_default(&test_site());
        change(&site);
        let server = Serving::start(&site, &[]);
        let report = &server.report;
        assert_eq!(report["theme"]["state"], json!("not-loaded"), "{code}");
        let refused = report["extensions"]["refused"].as_array().unwrap();
        let own = refused
            .iter()
            .find(|one| one["path"] == json!(format!("extensions/{CHILD}")));
        assert_eq!(own.unwrap()["reason"], json!(code));
        let page = server.get("/about/team/");
        assert_eq!(page.status, 200, "{code}");
        let text = page.text();
        assert!(text.contains("Ana and Bo."), "{code}: {text}");
        assert!(!text.contains("/assets/"), "{code}: {text}");
        for asset in ["/assets/site.css", "/assets/mode.js"] {
            assert_eq!(server.get(asset).status, 404, "{code}: {asset}");
        }
        assert!(server.log().contains(CHILD), "{code}: {}", server.log());
        drop(server);
        // The same is told before a commit.
        let (words, report) = validated(&site, 78);
        assert!(words.contains(&format!("error[{code}]")), "{words}");
        assert!(words.contains("error[theme-refused]"), "{words}");
        assert!(words.contains("cannot be shown with its parent"), "{words}");
        assert_eq!(report["children"], json!(null));
    }
}
