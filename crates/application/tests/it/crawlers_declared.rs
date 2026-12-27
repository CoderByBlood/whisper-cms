//! Contract tests of what extensions say that crawlers may not read: `[discovery]` in the manifest, and what
//! `whisper validate` says of it (specs/038-sitemaps-discovery contracts/configuration.md, FR-036).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::path::Path;

use application::configuration::ProblemCode;
use application::discovery::review_declared;
use application::extensions::{NoticeCode, check_installed};
use domain::configuration::{CrawlerPath, SiteConfiguration};
use domain::extension::{Capability, Need};
use domain::policy::{Grants, PolicySet};
use testkit::fakes::FakePackageFiles;
use testkit::packages::{Package, modules};

use crate::history::{SITE, settings};
use crate::support::packages::{Shop, extension, module, policy, problems, signed};

const TOP: &str = "/site/extensions";

/// `package` with `more` in its manifest, which can be read by host interfaces that have the table.
fn stating(package: Package, need: Need, more: &str) -> Package {
    package
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::GuideCrawlers, need)
        .stating(more)
}

/// The setting, code, and message of each problem of a plugin with `more`.
fn of(more: &str) -> Vec<(String, ProblemCode, String)> {
    let package = stating(Package::plugin("acme/seo", "1.0.0"), Need::Required, more);
    let checked = Shop::with(&signed(package)).check(None, None);
    let told = problems(checked).into_iter().map(|one| {
        assert!(one.position.is_some() && one.help.is_some(), "{one:?}");
        (one.setting.unwrap_or_default(), one.code, one.message)
    });
    told.collect()
}

#[test]
fn a_plugin_and_a_theme_say_what_crawlers_may_not_read() {
    let more = "[discovery]\ndisallow = [\"/cart/\", \"/*.pdf$\"]\n[discovery.crawlers.GPTBot]\ndisallow = [\"/\"]\n";
    let theme = Package::theme("acme/plain", "1.0.0").with("module.wasm", &module("acme/plain"));
    for package in [Package::plugin("acme/seo", "1.0.0"), theme] {
        let package = signed(stating(package, Need::Optional, more));
        let checked = Shop::with(&package).check(None, None).unwrap();
        let rules = &checked.manifest().crawlers;
        let all: Vec<_> = { rules.all().disallow().iter() }
            .map(CrawlerPath::as_str)
            .collect();
        assert_eq!(all, ["/*.pdf$", "/cart/"]);
        let named: Vec<_> = rules.named().iter().collect();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].0.as_str(), "GPTBot");
        assert_eq!(named[0].1.disallow().len(), 1);
    }
    // The capability is also for filters, and an empty table says nothing.
    for more in ["", "[discovery]\n"] {
        let package = stating(Package::plugin("acme/seo", "1.0.0"), Need::Required, more);
        let checked = Shop::with(&signed(package)).check(None, None).unwrap();
        assert!(checked.manifest().crawlers.is_empty());
    }
}

#[test]
fn every_mistake_is_told_at_its_place() {
    let (value, typed, unknown) = (
        ProblemCode::InvalidValue,
        ProblemCode::WrongType,
        ProblemCode::UnknownSetting,
    );
    for (more, setting, code) in [
        ("[discovery]\ndisallow = 1\n", "discovery.disallow", typed),
        (
            "[discovery]\ndisallow = [\"a\"]\n",
            "discovery.disallow",
            value,
        ),
        (
            "[discovery]\nallow = [\"/a/\"]\n",
            "discovery.allow",
            unknown,
        ),
        ("[discovery]\ncrawlers = 1\n", "discovery.crawlers", typed),
        (
            "[discovery.crawlers.\"a b\"]\ndisallow = [\"/\"]\n",
            "discovery.crawlers.a b",
            value,
        ),
        (
            "[discovery.crawlers.x]\ndisallow = [\"/\"]\nallow = [\"/a/\"]\n",
            "discovery.crawlers.x.allow",
            unknown,
        ),
        (
            "[discovery.crawlers.x]\n",
            "discovery.crawlers.x.disallow",
            ProblemCode::MissingSetting,
        ),
    ] {
        let found = of(more);
        let found: Vec<_> = found
            .iter()
            .map(|(setting, code, _)| (setting.as_str(), *code))
            .collect();
        assert_eq!(found, [(setting, code)], "{more}");
    }
    let no_table =
        Package::plugin("acme/seo", "1.0.0").manifest_with("kind =", "discovery = 1\nkind =");
    let found = problems(Shop::with(&signed(no_table)).check(None, None));
    assert!(found.iter().any(|one| one.code == typed), "{found:?}");
}

#[test]
fn the_table_needs_the_capability_and_a_theme_with_code() {
    let more = "[discovery]\ndisallow = [\"/cart/\"]\n";
    let bare = Package::plugin("acme/seo", "1.0.0").stating(more);
    let found = problems(Shop::with(&signed(bare)).check(None, None));
    let found: Vec<_> = found
        .iter()
        .map(|one| (one.code, one.setting.as_deref()))
        .collect();
    assert_eq!(
        found,
        [(ProblemCode::CapabilityNotRequested, Some("discovery"))]
    );
    let child = Package::child("acme/harbour", "0.1.0", ("whispercms/default", "^0.1"));
    let found = problems(Shop::with(&signed(child.stating(more))).check(None, None));
    let [one] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(one.code, ProblemCode::ChildWithCode);
    let help = "delete it: the parent says what crawlers may not read";
    assert_eq!(one.help.as_deref(), Some(help));
}

/// A policy that lets each of `extensions` guide crawlers.
fn granting(extensions: &[&str]) -> PolicySet {
    let grants = extensions
        .iter()
        .map(|id| Grants::new(extension(id), vec![Capability::GuideCrawlers]).unwrap());
    policy(&[("acme", &[1])])
        .with_grants(grants.collect())
        .unwrap()
}

/// What is told of `packages` on a site with these `rules` of its owner and the grants of `policy`.
fn told(site: &SiteConfiguration, packages: &[(&str, Package)], policy: &PolicySet) -> Vec<String> {
    let top = Path::new(TOP);
    let files = packages
        .iter()
        .fold(FakePackageFiles::default(), |files, (id, package)| {
            signed(package.clone()).add_to(files, &top.join(id))
        });
    let mut shop = Shop::new(files);
    let shape = modules::answering_shape();
    shop.modules = shop.modules.shaping(&module("acme/plain"), shape);
    let installed = check_installed(&shop.ports(), top, Some(policy));
    assert_eq!(
        installed.loaded.len(),
        packages.len(),
        "{:?}",
        installed.refused
    );
    let notices = review_declared(top, site, &installed, policy).into_iter();
    let notices = notices.map(|notice| {
        assert_eq!(notice.code, NoticeCode::DiscoveryNotUsed);
        assert!(notice.file.starts_with(top), "{}", notice.message);
        assert!(notice.file.ends_with("extension.toml"));
        assert_ne!(notice.help, "");
        notice.message
    });
    notices.collect()
}

/// The table with `paths` for all crawlers.
fn all(paths: &[String]) -> String {
    format!("[discovery]\ndisallow = {paths:?}\n")
}

/// A site whose owner allows an address.
fn allowing() -> String {
    format!("{SITE}[robots]\nallow = [\"/shop/open/\"]\n")
}

#[test]
fn what_is_not_in_robots_txt_is_told_with_the_reason() {
    let plugin = |id: &str, need, paths: &[&str]| {
        let paths: Vec<_> = paths.iter().map(|path| (*path).to_owned()).collect();
        stating(Package::plugin(id, "1.0.0"), need, &all(&paths))
    };
    let site = settings(&allowing());
    let good = ("acme/a", plugin("acme/a", Need::Required, &["/cart/"]));
    let grants = granting(&["acme/a", "acme/b"]);
    assert_eq!(told(&site, std::slice::from_ref(&good), &grants), [""; 0]);
    let many = ["/", "/s", "/sh", "/shop/", "/shop/open/x", "/fine/"];
    let named = "[discovery.crawlers.GPTBot]\ndisallow = [\"/shop/open/y\"]\n";
    let wrong = plugin("acme/b", Need::Required, &many).stating(named);
    assert_eq!(
        told(&site, &[good.clone(), ("acme/b", wrong)], &grants),
        [
            "rules, `/`, of `acme/b` for crawlers are not in robots.txt: they would shut out all crawlers",
            "rules, `/s`, `/sh`, `/shop/`, and 2 more, of `acme/b` for crawlers are not in robots.txt: the site \
             allows `/shop/open/`",
        ]
    );
    // An optional request that is not granted; a required one is told of as a missing grant.
    let packages = [
        ("acme/c", plugin("acme/c", Need::Optional, &["/c/"])),
        ("acme/d", plugin("acme/d", Need::Required, &["/d/"])),
    ];
    assert_eq!(
        told(&site, &packages, &grants),
        [
            "the rules of `acme/c` for crawlers are not in robots.txt: the policy does not grant `guide-crawlers`"
        ]
    );
    let below = settings(&SITE.replace("example.com/", "example.com/blog/"));
    assert_eq!(
        told(&below, &[good], &grants),
        [
            "the rules of `acme/a` for crawlers are not in robots.txt: the site is below a path, where crawlers do \
          not look for the file"
        ]
    );
}

/// Only the theme that shows the site matters.
#[test]
fn a_theme_that_does_not_show_the_site_is_not_told_of() {
    let theme = Package::theme("acme/plain", "1.0.0").with("module.wasm", &module("acme/plain"));
    let theme = stating(theme, Need::Required, &all(&["/".to_owned()]));
    let packages = [("acme/plain", theme)];
    let grants = granting(&["acme/plain"]);
    assert_eq!(told(&settings(SITE), &packages, &grants), [""; 0]);
    let shown = settings(SITE).with_theme(Some(extension("acme/plain")));
    assert_eq!(told(&shown, &packages, &grants).len(), 1);
}

/// Many extensions with long rules do not fit into the file.
#[test]
fn rules_that_would_make_the_file_too_long_are_told() {
    let ids = ["acme/a", "acme/b", "acme/c", "acme/d"];
    let packages = ids.map(|id| {
        let of = |crawler: &str| {
            let paths: Vec<_> = (0..90)
                .map(|n| format!("/{}{n}{crawler}/{}", &id[5..], "x".repeat(480)))
                .collect();
            format!("[discovery.crawlers.bot-{crawler}]\ndisallow = {paths:?}\n")
        };
        let more: String = ["a", "b", "c", "d"]
            .iter()
            .map(|crawler| of(crawler))
            .collect();
        (
            id,
            stating(Package::plugin(id, "1.0.0"), Need::Required, &more),
        )
    });
    let told = told(&settings(SITE), &packages, &granting(&ids));
    let last = told.last().unwrap();
    assert!(last.ends_with("the file would become too long"), "{last}");
}
