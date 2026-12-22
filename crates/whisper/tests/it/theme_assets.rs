//! Process tests of a theme's assets (specs/025-theme-runtime US4).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use testkit::http::ask;
use testkit::packages::{Package, modules};

use crate::extensions::acme;
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, configuration, shown, theme};

/// A page that names its style sheet.
const PAGE: &[u8] = b"<link rel=\"stylesheet\" href=\"{{ asset(\"css/site.css\") }}\">";

/// The theme whose `css/site.css` has `styles`.
fn styled(styles: &str) -> Package {
    let answer = r#"{"template":"page","context":{}}"#;
    let module = modules::answering(&[], &[answer]);
    let package = theme(&["GET fallback"], &module)
        .with("templates/page.html", PAGE)
        .with("assets/css/site.css", styles.as_bytes())
        .with("assets/js/site.js", b"0123456789");
    package.signed(&acme()).unwrap()
}

/// The address of the style sheet on the page of `server` at `address`.
fn link(server: &Serving, address: &str) -> String {
    let text = server.get(address).text();
    let link = text.split("href=\"").nth(1).unwrap();
    link.split('"').next().unwrap().to_owned()
}

/// The site with this theme, pulled.
fn site(package: &Package) -> Site {
    let site = shown(Some(THEME), &[(THEME, package)]);
    assert_status(&site.pull(&[]), 0);
    site
}

/// Scenarios 1, 2, and 4.
#[test]
fn a_page_leads_to_its_style_sheet_which_a_browser_keeps_until_it_changes() {
    let first = {
        let site = site(&styled("p { color: red }"));
        let server = Serving::start(&site, &[]);
        let address = link(&server, "/about/");
        let (path, _) = address.split_once("?v=").unwrap();
        assert_eq!(path, "/assets/css/site.css");
        let kept = server.get(&address);
        assert_eq!(
            (kept.status, kept.text().as_str()),
            (200, "p { color: red }")
        );
        assert_eq!(kept.header("content-type"), Some("text/css; charset=utf-8"));
        let lasting = "public, max-age=31536000, immutable";
        assert_eq!(kept.header("cache-control"), Some(lasting));
        for other in [path.to_owned(), format!("{path}?v=0123456789abcdef")] {
            let reply = server.get(&other);
            assert_eq!(reply.status, 200);
            assert_eq!(reply.header("cache-control"), Some("no-cache"), "{other}");
            assert_eq!(reply.header("etag"), kept.header("etag"));
        }
        let part = ask(
            server.address,
            "GET",
            "/assets/js/site.js",
            &["Range: bytes=2-4"],
        )
        .unwrap();
        assert_eq!((part.status, part.text().as_str()), (206, "234"));
        let none = server.get("/assets/none.css");
        assert_eq!(none.status, 404);
        assert!(none.text().starts_with("<link"), "{}", none.text());
        address
    };
    let site = site(&styled("p { color: blue }"));
    let server = Serving::start(&site, &[]);
    assert_ne!(link(&server, "/about/"), first);
}

/// A site below a path has its assets there too.
#[test]
fn the_assets_of_a_site_below_a_path_are_below_it() {
    let site = shown(Some(THEME), &[(THEME, &styled("p {}"))]);
    let toml = configuration(Some(THEME));
    let named = toml
        .lines()
        .find(|line| line.starts_with("base_address"))
        .unwrap();
    let below = named.replace("/\"", "/blog/\"");
    let toml = toml.replace(named, &below);
    let toml = toml
        .replace("\"/old/\"", "\"/blog/old/\"")
        .replace("\"/about/\"", "\"/blog/about/\"");
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    let address = link(&server, "/blog/about/");
    assert!(
        address.starts_with("/blog/assets/css/site.css?v="),
        "{address}"
    );
    assert_eq!(server.get(&address).text(), "p {}");
    assert_eq!(server.get("/assets/css/site.css").status, 404);
}
