//! The search page of a site with a theme (specs/030-site-search US4). What both SDKs get, and what their
//! lookups by words give (US5), is compared in `theme_parity`.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use testkit::packages::{Package, modules};

use crate::extensions::acme;
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::{THEME, configuration, everything, shown, theme};

/// A page for a search, a page for everything else, and a form on both.
const TEMPLATE: &str = "<p>{{ route }}, {{ found.kind }}</p>\n\
    {%- if site.search %}<form action=\"{{ site.search }}\" lang=\"{{ site.language }}\"></form>{% endif %}\n\
    <input value=\"{{ found.search }}\">\n\
    {%- for item in found.items %}<a href=\"{{ item.address }}\">{{ item.title }}</a>{% endfor %}\n\
    <a rel=\"next\" href=\"{{ found.next }}\">{{ found.total }}</a>\n";

/// A theme with `routes`, which gives the matching one of `answers`, signed.
fn answering(routes: &[&str], answers: &[&str]) -> Package {
    let theme = theme(routes, &modules::answering(&[], answers));
    let theme = theme.with("templates/page.html", TEMPLATE.as_bytes());
    theme.signed(&acme()).unwrap()
}

/// The site with `package` as its theme, and `settings`.
fn site(package: &Package, language: &str, settings: &str) -> Site {
    let site = shown(Some(THEME), &[(THEME, package)]);
    let named = format!("[site]\nlanguage = \"{language}\"\n");
    let toml = configuration(Some(THEME)).replace("[site]\n", &named) + settings;
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    site
}

/// Scenarios 1, 4, and 5.
#[test]
fn the_route_for_searches_gets_the_search_and_its_results() {
    let (search, any) = (everything("search"), everything("any"));
    let package = answering(&["GET search", "GET fallback"], &[&search, &any]);
    let server = Serving::start(&site(&package, "en", "\n[search]\nbase = \"find\"\n"), &[]);
    let reply = server.get("/find/?q=one");
    let page = reply.text();
    assert_eq!(
        (reply.status, reply.header("x-robots-tag")),
        (200, Some("noindex"))
    );
    for part in [
        "<p>search, search</p>",
        "<form action=\"/find/\" lang=\"en\">",
        "<input value=\"one\">",
        "href=\"/find/page/2/?q=one\">2</a>",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let page = server.get("/find/?q=%22%3E%3Cscript%3E").text();
    assert!(
        page.contains("value=\"&quot;&gt;&lt;script&gt;\""),
        "{page}"
    );
    assert!(!page.contains("<script>"), "{page}");
    let home = server.get("/").text();
    assert!(home.contains("<form action=\"/find/\""), "{home}");
    assert_eq!(server.get("/search/?q=one").status, 404);
}

/// Scenario 2, and a site without a search.
#[test]
fn a_theme_that_knows_no_searches_answers_with_its_fallback() {
    let package = answering(&["GET fallback"], &[&everything("any")]);
    let server = Serving::start(&site(&package, "en", ""), &[]);
    let page = server.get("/search/?q=one").text();
    assert!(page.contains("<p>any, search</p>"), "{page}");
    assert!(page.contains(">Second</a>"), "{page}");

    let server = Serving::start(&site(&package, "en", "\n[search]\nenabled = false\n"), &[]);
    let reply = server.get("/search/?q=one");
    let page = reply.text();
    assert_eq!(reply.status, 404);
    assert!(page.contains("<p>any, not-found</p>"), "{page}");
    assert!(!page.contains("<form"), "{page}");
}

/// Scenario 3.
#[test]
fn a_theme_that_fails_leaves_the_results_on_the_built_in_page() {
    let package = answering(
        &["GET search", "GET fallback"],
        &["no answer", &everything("any")],
    );
    let server = Serving::start(&site(&package, "en", ""), &[]);
    let reply = server.get("/search/?q=one");
    let page = reply.text();
    assert_eq!(
        (reply.status, reply.header("x-robots-tag")),
        (200, Some("noindex"))
    );
    assert!(page.contains("for “one”"), "{page}");
    assert!(
        page.contains(">First</a>") || page.contains(">Second</a>"),
        "{page}"
    );
}

/// A theme may say more to search engines, and not less.
#[test]
fn the_header_of_a_theme_stands_beside_that_of_the_search_page() {
    let answer = r#"{"template":"page","headers":[["x-robots-tag","noarchive"]],"context":{}}"#;
    let package = answering(&["GET fallback"], &[answer]);
    let server = Serving::start(&site(&package, "en", ""), &[]);
    let reply = server.get("/search/");
    let headers = reply
        .headers
        .iter()
        .filter(|(name, _)| name == "x-robots-tag");
    let mut all: Vec<&str> = headers.map(|(_, value)| value.as_str()).collect();
    all.sort_unstable();
    assert_eq!(all, ["noarchive", "noindex"]);
}
