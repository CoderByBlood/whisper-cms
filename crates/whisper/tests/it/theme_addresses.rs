//! Process tests of the addresses of a theme's own (specs/025-theme-runtime US6).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use testkit::packages::{Package, modules};

use crate::extension_load::told;
use crate::extensions::{Shop, acme};
use crate::serving::Serving;
use crate::site_repository::{Site, assert_status};
use crate::themes::{THEME, everything, shown, theme};

/// The theme with `routes`, whose routes answer the request that they were given.
fn projects(routes: &[&str]) -> Package {
    let answers: Vec<String> = routes.iter().map(|route| everything(route)).collect();
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let package = theme(routes, &modules::answering(&[], &answers));
    package.signed(&acme()).unwrap()
}

/// The site with this theme, pulled.
fn site(package: &Package) -> Site {
    let site = shown(Some(THEME), &[(THEME, package)]);
    assert_status(&site.pull(&[]), 0);
    site
}

/// Scenario 1.
#[test]
fn a_theme_answers_at_addresses_of_its_own() {
    let package = projects(&["GET fallback", "GET /projects/{name}/"]);
    let site = site(&package);
    assert_status(&site.whisper(&["validate"], &[], None), 0);
    let (_, errors) = told(&site);
    assert!(!errors.contains("do not get to"), "{errors}");
    let server = Serving::start(&site, &[]);
    let page = server.get("/projects/boat/");
    assert_eq!(page.status, 200);
    let text = page.text();
    assert!(
        text.contains("<p>GET /projects/{name}/, address</p>"),
        "{text}"
    );
    let moved = server.get("/Projects/boat?a=b");
    assert_eq!(moved.status, 301);
    assert_eq!(moved.header("location"), Some("/projects/boat/?a=b"));
    assert_eq!(server.get("/projects/").status, 404);
}

/// Content and redirects come first; both `whisper validate` and a start tell of the routes behind them.
#[test]
fn a_route_behind_content_is_told_of_and_content_wins() {
    let routes = ["GET fallback", "GET /about/", "GET /old/", "GET /projects/"];
    let site = site(&projects(&routes));
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, 78);
    let errors = crate::process::text(&output.stderr);
    for route in ["GET /about/", "GET /old/"] {
        let problem = format!("error[route-taken]: the theme's route `{route}` could match");
        assert!(errors.contains(&problem), "{errors}");
    }
    let (_, errors) = told(&site);
    let warning =
        "warning: visitors do not get to `GET /about/`, `GET /old/` of the theme acme/plain";
    assert!(errors.contains(warning), "{errors}");
    let server = Serving::start(&site, &[]);
    assert!(server.get("/about/").text().contains("About"));
    assert_eq!(server.get("/old/").status, 301);
    assert!(server.get("/projects/").text().contains("GET /projects/"));
}

/// FR-021: there is no built-in page for an address of the theme's own.
#[test]
fn an_address_whose_handler_fails_has_no_page_and_then_waits() {
    let module = crate::themes::handling("unreachable");
    let package = theme(&["GET fallback", "GET /projects/"], &module);
    let site = site(&package.signed(&acme()).unwrap());
    let server = Serving::start(&site, &[]);
    for _ in 0..5 {
        assert_eq!(server.get("/projects/").status, 500);
    }
    let waiting = server.get("/projects/");
    assert_eq!(waiting.status, 503);
    let seconds: u64 = waiting.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=60).contains(&seconds), "{seconds}");
    // Other pages are still shown.
    assert_eq!(server.get("/about/").status, 200);
}

/// Scenario 3.
#[test]
fn the_routes_of_a_theme_are_listed_before_it_is_installed_and_after() {
    let shop = Shop::new();
    let package = projects(&["GET fallback", "GET /projects/{name}/"]);
    let folder = shop.offer("plain", &package);
    let listed = "routes\n  GET fallback\n  GET /projects/{name}/\n";
    let routes = serde_json::json!(["GET fallback", "GET /projects/{name}/"]);
    let install = ["install", &folder, "--site", "site/repository"];
    for command in [&["validate", &folder][..], &install] {
        let (report, _) = shop.run(command, 0);
        assert!(report.contains(listed), "{report}");
        let report = shop.report(command, 0);
        assert_eq!(report["extension"]["routes"], routes);
    }
}
