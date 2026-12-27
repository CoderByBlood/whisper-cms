//! Process tests of what the owner says that crawlers may read (specs/038-sitemaps-discovery US7, FR-011, FR-013,
//! FR-028).

use testkit::packages::modules;

use crate::extensions::acme;
use crate::process::text;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status, site_toml};
use crate::themes::{THEME, everything, shown, theme};

const RULES: &str = "
[robots]
disallow = [\"/drafts/\"]
allow = [\"/drafts/open/\"]

[robots.crawlers.GPTBot]
disallow = [\"/\"]
";

/// A site with `toml` as its settings, pulled.
fn site(toml: &str) -> Site {
    let site = Site::new(ONE);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    site
}

/// SC-010.
#[test]
fn robots_txt_has_the_rules_of_the_owner() {
    let site = site(&(site_toml(ONE) + RULES));
    assert_status(&site.whisper(&["validate"], &[], None), 0);
    let server = Serving::start(&site, &[]);
    let answer = server.get("/robots.txt");
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.text(),
        "User-agent: *
Allow: /drafts/open/
Disallow: /_whisper/
Disallow: /drafts/

User-agent: GPTBot
Allow: /drafts/open/
Disallow: /
Disallow: /_whisper/
Disallow: /drafts/

Sitemap: http://localhost:8080/sitemap.xml
"
    );
}

#[test]
fn mistakes_are_told_by_the_check() {
    let redirect =
        "\n[[redirects]]\nfrom = \"/robots.txt\"\nto = \"/a/\"\n[robots]\ndisallow = [\"a\"]\n";
    let wrong = site(&(site_toml(ONE) + "\n[robots]\ndisallow = [\"a\"]\n"));
    let checked = wrong.whisper(&["validate"], &[], None);
    assert_status(&checked, 78);
    let told = text(&checked.stderr);
    assert!(
        told.contains("error[invalid-value]: `robots.disallow` must have paths"),
        "{told}"
    );
    let hidden = site(&(site_toml(ONE) + &redirect.replace("\"a\"", "\"/a/\"")));
    let checked = hidden.whisper(&["validate"], &[], None);
    assert_status(&checked, 78);
    let told = text(&checked.stderr);
    let expected = "error[reserved-address]: `redirects[0].from` is the address of a file that WhisperCMS writes";
    assert!(told.contains(expected), "{told}");
}

#[test]
fn below_a_path_the_line_for_the_host_is_told() {
    let toml = site_toml(ONE).replace("http://localhost:8080/", "http://localhost:8080/blog/");
    let site = site(&(toml + RULES));
    let checked = site.whisper(&["validate"], &[], None);
    assert_status(&checked, 0);
    let told = text(&checked.stderr) + &text(&checked.stdout);
    for part in [
        "robots-elsewhere",
        "`http://localhost:8080/robots.txt`",
        "`Sitemap: http://localhost:8080/blog/sitemap.xml`",
    ] {
        assert!(told.contains(part), "`{part}` in {told}");
    }
    let server = Serving::start(&site, &[]);
    for path in ["/robots.txt", "/blog/robots.txt"] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
}

/// A theme's own address behind a file for crawlers is told of, and the file wins.
#[test]
fn a_theme_cannot_have_the_address_of_robots_txt() {
    let routes = ["GET fallback", "GET /robots.txt/"];
    let answers = routes.map(everything);
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let package = theme(&routes, &modules::answering(&[], &answers));
    let package = package.signed(&acme()).unwrap();
    let site = shown(Some(THEME), &[(THEME, &package)]);
    assert_status(&site.pull(&[]), 0);
    let checked = site.whisper(&["validate"], &[], None);
    assert_status(&checked, 78);
    let told = text(&checked.stderr);
    let expected = "error[route-taken]: the theme's route `GET /robots.txt/` could match";
    assert!(told.contains(expected), "{told}");
    let server = Serving::start(&site, &[]);
    assert!(
        server
            .get("/robots.txt")
            .text()
            .starts_with("User-agent: *\n")
    );
    let log = server.log();
    let warning = "visitors do not get to `GET /robots.txt/` of the theme";
    assert!(log.contains(warning), "{log}");
}
