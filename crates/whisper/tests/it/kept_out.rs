//! Process tests of sites that search engines are kept out of (specs/038-sitemaps-discovery US3, SC-005).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use testkit::http::{Reply, ask};
use testkit::packages::Package;

use crate::callers::{SHOP, endpoint, plugin};
use crate::crawling::{crawled, start, writings};
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{Site, TWO, site_toml};
use crate::terminal::Terminal;
use crate::themes::{THEME, answering, configuration, only, shown};

const TAG: &str = "noindex, nofollow";

fn told(reply: &Reply) -> Vec<&str> {
    let headers = reply.headers.iter();
    let headers = headers.filter(|(name, _)| name == "x-robots-tag");
    headers.map(|(_, value)| value.as_str()).collect()
}

/// A site of [`shown`] with `more` in its `site.toml`.
fn site(theme: Option<&str>, packages: &[(&str, &Package)], more: &str) -> Site {
    let site = shown(theme, packages);
    let toml = configuration(theme) + more;
    let picture: &[u8] = b"\x89PNG";
    site.commit(
        "main",
        &[
            ("site.toml", toml.as_bytes()),
            ("media/picture.png", picture),
        ],
    );
    site
}

const OFF: &str = "\n[discovery]\nsearch_engines = false\n";

/// The addresses whose answers are looked at, without a theme or with whatever theme.
const PLACES: [&str; 9] = [
    "/",
    "/feed/",
    "/feed/atom/",
    "/media/picture.png",
    "/nothing/",
    "/robots.txt",
    "/_whisper/health",
    "/sitemap.xml",
    "/search/?q=a",
];

/// Whether every answer of `server` says that it is not to be listed.
fn all_say_it(server: &Serving) {
    for place in PLACES {
        let reply = server.get(place);
        assert!(told(&reply).contains(&TAG), "{place}: {:?}", reply.headers);
        let post = ask(server.address, "POST", place, &["Content-Length: 0"]).unwrap();
        assert_eq!((post.status, told(&post)), (405, vec![TAG]), "{place}");
    }
    let robots = server.get("/robots.txt");
    let open = "User-agent: *\nDisallow: /_whisper/\n";
    assert_eq!((robots.status, robots.text().as_str()), (200, open));
    for gone in ["/sitemap.xml", "/sitemap-site-1.xml", "/wp-sitemap.xml"] {
        assert_eq!(server.get(gone).status, 404, "{gone}");
    }
    assert_eq!(writings(server), 0);
}

#[test]
fn one_setting_keeps_a_site_out_whatever_shows_it() {
    let built_in = start(&site(None, &[], OFF));
    assert_eq!(built_in.report["kept_out"], "setting");
    follows_the_schema(&built_in.report);
    all_say_it(&built_in);

    let theme = answering();
    all_say_it(&start(&site(Some(THEME), &[(THEME, &theme)], OFF)));

    let broken = only(&crate::themes::handling("unreachable"));
    let server = start(&site(Some(THEME), &[(THEME, &broken)], OFF));
    all_say_it(&server);
}

#[test]
fn the_endpoints_of_plugins_say_it() {
    let shop = plugin("acme/shop", &endpoint("look", "GET", "look", ""), &[]);
    let server = start(&site(None, &[("acme/shop", &shop)], OFF));
    let reply = server.get(&format!("{SHOP}look"));
    assert_eq!(told(&reply), [TAG], "{}", reply.status);
}

/// A site with two environments and `more` in its `site.toml`, on both branches.
fn two(more: &str) -> Site {
    let site = Site::new(TWO);
    let toml = site_toml(TWO) + more;
    for branch in ["main", "staging"] {
        site.commit(branch, &[("site.toml", toml.as_bytes())]);
    }
    site
}

fn serving(site: &Site, environment: &str) -> Serving {
    Serving::start(site, &["--environment", environment, "--log", "info"])
}

#[test]
fn only_the_public_environment_can_be_listed() {
    let named = "\n[discovery]\npublic_environment = \"staging\"\n";
    for (more, public, other) in [
        ("", "production", "staging"),
        (named, "staging", "production"),
    ] {
        let site = two(more);
        let server = serving(&site, other);
        assert_eq!(server.report["kept_out"], "environment");
        all_say_it(&server);
        drop(server);
        let server = serving(&site, public);
        assert_eq!(server.report["kept_out"], serde_json::Value::Null);
        follows_the_schema(&server.report);
        assert_eq!(crawled(&server, "/sitemap.xml").status, 200);
        assert!(server.get("/robots.txt").text().contains("\nSitemap: http"));
        for place in [
            "/",
            "/sitemap.xml",
            "/robots.txt",
            "/nothing/",
            "/_whisper/health",
        ] {
            assert_eq!(told(&server.get(place)), <[&str; 0]>::default(), "{place}");
        }
    }
}

/// The lines of a server of `site` in `environment` until it serves.
fn lines(site: &Site, environment: &str) -> String {
    let mut terminal: Terminal = crate::serve_stop::terminal(site, &["--environment", environment]);
    crate::serve_stop::serving(&mut terminal);
    terminal.type_keys(crate::serve_stop::CTRL_C);
    terminal.finish().1
}

#[test]
fn a_server_says_at_its_start_whether_it_can_be_listed() {
    let site = two("");
    let shown = lines(&site, "production");
    assert!(
        shown.contains("search engines  may list this site"),
        "{shown}"
    );
    let shown = lines(&site, "staging");
    let asked = "search engines  are asked not to list this site: ";
    let reason = "this is `staging`, and the public environment is `production`";
    assert!(shown.contains(&format!("{asked}{reason}")), "{shown}");
    let shown = lines(&two(OFF), "production");
    let reason = "`discovery.search_engines` is `false`";
    assert!(shown.contains(&format!("{asked}{reason}")), "{shown}");
}
