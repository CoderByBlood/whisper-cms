//! Process tests of themes and plugins that say what crawlers may not read (specs/038-sitemaps-discovery US11,
//! FR-036).

use domain::extension::{Capability, Need};
use serde_json::json;
use testkit::packages::{Package, modules};

use crate::extensions::{Shop, acme};
use crate::plugin_content::LANGUAGES;
use crate::process::text;
use crate::proposals::{RequestReceived, ending};
use crate::sdk::{build, fixture};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, answering, configuration, everything, shown, theme};

const PLUGIN: &str = "acme/seo";

/// What the plugin says: one for all, one crawler shut out, and one against the owner.
const DECLARED: &str = "[discovery]\ndisallow = [\"/cart/\", \"/open/x/\"]\n\
    [discovery.crawlers.GPTBot]\ndisallow = [\"/\"]\n";

/// `package` that says `declared`, if the site lets it, signed.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn saying(package: Package, declared: &str) -> Package {
    package
        .manifest_with("\"^0.3\"", "\"^0.3.15\"")
        .requesting(Capability::GuideCrawlers, Need::Optional)
        .stating(declared)
        .signed(&acme())
        .unwrap()
}

/// A site with `plugin`, whose settings have `more`.
fn site(plugin: &Package, more: &str) -> Site {
    let site = shown(Some(THEME), &[(THEME, &answering()), (PLUGIN, plugin)]);
    let toml = configuration(Some(THEME)) + more;
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    site
}

/// The robots.txt of `server` before the line with the sitemap.
#[expect(
    clippy::unwrap_used,
    reason = "a test helper: a failure fails the test"
)]
fn robots(server: &Serving) -> String {
    let answer = server.get("/robots.txt").text();
    answer.split_once("\nSitemap: ").unwrap().0.to_owned()
}

const NOBODY: &str = "User-agent: *\nDisallow: /_whisper/\n";
const WITH_PLUGIN: &str = "User-agent: *\nDisallow: /_whisper/\nDisallow: /cart/\nDisallow: /open/x/\n\n\
    User-agent: GPTBot\nDisallow: /\nDisallow: /_whisper/\nDisallow: /cart/\nDisallow: /open/x/\n";

/// Scenario 1: until the site takes the grant back, or the plugin away.
#[test]
fn robots_txt_has_what_a_plugin_says_until_it_may_not() {
    let site = site(&saying(Package::plugin(PLUGIN, "1.0.0"), DECLARED), "");
    let now = || robots(&Serving::start(&site, &[]));
    assert_eq!(now(), WITH_PLUGIN);
    let grants =
        "schema = 1\nkind = \"grants\"\n[grants.\"acme/plain\"]\ncapabilities = [\"log\"]\n";
    site.commit("main", &[("policy/grants.toml", grants.as_bytes())]);
    let server = Serving::pulled(&site, &[]);
    assert_eq!(robots(&server), NOBODY, "{}", server.log());
    assert_status(&site.pull(&[]), 0);
    let checked = site.whisper(&["validate"], &[], None);
    let told = text(&checked.stdout) + &text(&checked.stderr);
    let why = "the rules of `acme/seo` for crawlers are not in robots.txt: the policy does not grant `guide-crawlers`";
    assert!(
        told.contains("discovery-not-used") && told.contains(why),
        "{told}"
    );
}

/// Scenario 2: what takes away what the owner says is left out, and the check says why.
#[test]
fn what_is_left_out_is_told_by_the_check() {
    let plugin = saying(Package::plugin(PLUGIN, "1.0.0"), DECLARED);
    let site = site(&plugin, "\n[robots]\nallow = [\"/open/\"]\n");
    assert_status(&site.pull(&[]), 0);
    let checked = site.whisper(&["validate"], &[], None);
    assert_status(&checked, 0);
    let told = text(&checked.stdout) + &text(&checked.stderr);
    let why = "rules, `/open/x/`, `/` for GPTBot, of `acme/seo` for crawlers are not in robots.txt: the site allows \
               `/open/`";
    assert!(told.contains(why), "{told}");
    let server = Serving::start(&site, &[]);
    let expected = "User-agent: *\nAllow: /open/\nDisallow: /_whisper/\nDisallow: /cart/\n";
    assert_eq!(robots(&server), expected);
}

/// The rules are declared, so they need no code that works: crawlers do not get in because a plugin fails.
#[test]
fn the_rules_of_a_plugin_in_quarantine_stay() {
    let failing = ending(
        PLUGIN,
        &[(RequestReceived, r#"{"status":410}"#)],
        "unreachable",
    );
    let site = site(&saying(failing, DECLARED), "");
    let server = Serving::start(&site, &[]);
    for _ in 0..7 {
        assert_eq!(server.get("/about/").status, 200);
    }
    server.log_with(&["an extension is in quarantine"]);
    assert_eq!(robots(&server), WITH_PLUGIN);
}

#[test]
fn a_theme_says_what_crawlers_may_not_read() {
    let routes = ["GET fallback"];
    let answers = [everything("fallback")];
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let package = saying(theme(&routes, &modules::answering(&[], &answers)), DECLARED);
    let named = shown(Some(THEME), &[(THEME, &package)]);
    assert_eq!(robots(&Serving::start(&named, &[])), WITH_PLUGIN);
    // One that does not show the site says nothing.
    let unnamed = shown(None, &[(THEME, &package)]);
    assert_eq!(robots(&Serving::start(&unnamed, &[])), NOBODY);
}

/// Both languages declare the same, and an owner sees it before installing.
#[test]
fn the_reports_of_an_extension_say_what_it_tells_crawlers() {
    for language in LANGUAGES {
        let shop = Shop::new();
        let built = build(&shop, &fixture(language, "seo"), "seo", 0);
        let expected = json!({
            "disallow": ["/search/"],
            "crawlers": { "GPTBot": { "disallow": ["/"] } },
        });
        assert_eq!(
            built["manifest"]["discovery"], expected,
            "{language}: {built}"
        );
        let again = arg(&fixture(language, "seo"));
        let (told, _) = shop.run(
            &["build", &again, "--out", &arg(&shop.work().join("two"))],
            0,
        );
        let lines = "tells crawlers in robots.txt what not to read\n  all: /search/\n  GPTBot: /\n";
        assert!(told.contains(lines), "{language}: {told}");
    }
    let shop = Shop::new();
    let offered = shop.offer("seo", &saying(Package::plugin(PLUGIN, "1.0.0"), DECLARED));
    let (told, _) = shop.run(&["validate", &offered], 0);
    let lines =
        "tells crawlers in robots.txt what not to read\n  all: /cart/, /open/x/\n  GPTBot: /\n";
    assert!(told.contains(lines), "{told}");
    let report = shop.report(&["validate", &offered], 0);
    let said = &report["extension"]["discovery"];
    assert_eq!(said["disallow"], json!(["/cart/", "/open/x/"]), "{report}");
    let silent = shop.offer(
        "plain",
        &Package::plugin(PLUGIN, "1.0.0").signed(&acme()).unwrap(),
    );
    let report = shop.report(&["validate", &silent], 0);
    assert_eq!(report["extension"]["discovery"], json!(null), "{report}");
}
