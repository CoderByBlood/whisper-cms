//! Process tests of the built-in pages of `whisper serve` (specs/025-theme-runtime FR-031 to FR-033):
//! what they show, that they are the same whatever ails the theme, and WCAG 2.2 AA by rules.

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use testkit::http::Reply;

use crate::menu_pages::{change, serve};
use crate::serving::Serving;
use crate::site_repository::Site;
use crate::themes::{ADDRESSES, THEME, handling, only, shown};

/// The text between `before` and `after` in `text`, each time.
fn between<'a>(text: &'a str, before: &str, after: &str) -> Vec<&'a str> {
    let parts = text.split(before).skip(1);
    parts
        .filter_map(|rest| rest.split_once(after).map(|(inside, _)| inside))
        .collect()
}

/// The answers of `server` to every one of [`ADDRESSES`].
fn pages(server: &Serving) -> Vec<Reply> {
    ADDRESSES
        .iter()
        .map(|(address, ..)| server.get(address))
        .collect()
}

#[test]
fn a_site_without_a_theme_shows_all_its_content() {
    let site = shown(None, &[]);
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["theme"]["state"], "none");
    for ((address, status, _, title), reply) in ADDRESSES.iter().zip(pages(&server)) {
        assert_eq!(reply.status, *status, "{address}");
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        let policy = "base-uri 'none'; object-src 'none'; frame-ancestors 'self'";
        assert_eq!(reply.header("content-security-policy"), Some(policy));
        assert_eq!(reply.header("etag"), None);
        let text = reply.text();
        assert!(text.contains("Pulled") && text.contains(title), "{text}");
        // A custom field, whose meaning only a theme knows.
        assert!(!text.contains("hush") && !text.contains("secret"), "{text}");
        assert!(
            !text.contains("<script") && !text.contains("Draft"),
            "{text}"
        );
    }
    let post = server.get("/2025/12/17/first/").text();
    for part in [
        "<title>First – Pulled</title>",
        "<h1>First</h1>",
        "<time datetime=\"2025-12-17T00:00:00Z\">17 December 2025</time> · ana",
        "<p>The <em>first</em> one</p>",
    ] {
        assert!(post.contains(part), "{part}: {post}");
    }
    let home = server.get("/").text();
    for part in [
        "<h1>Pulled</h1>",
        "<h2><a href=\"/2025/12/18/second/\">Second</a></h2>",
        "Page 1 of 2",
        "<a href=\"/page/2/\" rel=\"next\">Next page</a>",
    ] {
        assert!(home.contains(part), "{part}: {home}");
    }
    let second = server.get("/page/2/").text();
    assert!(second.contains("<a href=\"/\" rel=\"prev\">"), "{second}");
    assert!(
        second.contains("<title>Page 2 – Pulled</title>"),
        "{second}"
    );
    for (address, title) in [
        ("/category/guides/", "Guides"),
        ("/author/ana/", "ana"),
        ("/2025/12/", "2025-12"),
        ("/2025/12/17/", "2025-12-17"),
        ("/recipes/", "recipes"),
        ("/nothing/", "Not found"),
    ] {
        let text = server.get(address).text();
        assert!(
            text.contains(&format!("<title>{title} – Pulled</title>")),
            "{text}"
        );
        assert!(text.contains(&format!("<h1>{title}</h1>")), "{text}");
    }
}

/// FR-031: the same pages for each reason.
#[test]
fn whatever_ails_the_theme_the_pages_are_the_same() {
    let site = shown(None, &[]);
    let right: Vec<_> = pages(&Serving::start(&site, &[]))
        .into_iter()
        .map(|page| (page.status, page.body))
        .collect();
    // It fails 5 times, and is in quarantine for the rest.
    let failing = only(&handling("unreachable"));
    let silent = only(&handling(""));
    let sites = [
        ("not-loaded", shown(Some(THEME), &[])),
        ("active", shown(Some(THEME), &[(THEME, &failing)])),
        ("active", shown(Some(THEME), &[(THEME, &silent)])),
    ];
    for (state, site) in sites {
        let server = Serving::start(&site, &[]);
        assert_eq!(server.report["theme"]["state"], state);
        for (reply, right) in pages(&server).into_iter().zip(&right) {
            assert_eq!((reply.status, &reply.body), (right.0, &right.1));
            assert_eq!(reply.header("cache-control"), Some("no-store"));
        }
    }
}

/// specs/035-theme-regions-widgets FR-028: widgets change no built-in page, and no feed, whether there is no theme
/// or one that fails.
#[test]
fn placed_widgets_are_on_no_built_in_page() {
    let site = shown(None, &[]);
    let answers = |site: &Site| -> Vec<_> {
        let server = serve(site);
        let feed = server.get("/feed/");
        let all = pages(&server).into_iter().chain([feed]);
        all.map(|reply| (reply.status, reply.text())).collect()
    };
    let before = answers(&site);
    let widgets =
        "\n[regions]\nsidebar = [{ widget = \"recent-posts\" }, { widget = \"search\" }]\n";
    settings(&site, widgets);
    assert_eq!(answers(&site), before);
    let failing = shown(Some(THEME), &[(THEME, &only(&handling("unreachable")))]);
    settings(&failing, widgets);
    assert_eq!(answers(&failing), before);
}

/// The settings of a menu for the header, with an entry of every kind, one of them hidden, and three levels.
const MENU: &str = "
[menus]
main = [
  { front_page = true },
  { item = \"pages/about\", below = [
    { term = \"categories:guides\" },
    { label = \"More <b>\", below = [{ listing = \"recipes\" }] },
  ] },
  { item = \"posts/nowhere\", label = \"Hidden\" },
]

[menu_locations]
primary = \"main\"
";

/// Adds `more` to the settings of `site`.
fn settings(site: &Site, more: &str) {
    change(site, |text| format!("{text}{more}"));
}

/// specs/034-navigation-menus contracts/http.md: the header has the menu that the site assigned, whether there is
/// no theme or one that fails; feeds, and pages without anything to show, are as before.
#[test]
fn the_menu_of_the_header_is_shown_without_a_theme() {
    let bare = shown(None, &[]);
    let before = pages(&serve(&bare));
    let feed = serve(&bare).get("/feed/").body;

    let site = shown(None, &[]);
    settings(&site, MENU);
    let failing = shown(Some(THEME), &[(THEME, &only(&handling("unreachable")))]);
    settings(&failing, MENU);
    let list = |home: &str, about: &str, guides: &str| {
        format!(
            "<nav aria-label=\"Main\">\n<ul>\n<li><a href=\"/\"{home}>Pulled</a></li>\n\
             <li><a href=\"/about/\"{about}>About &lt;us&gt;</a>\n<ul>\n\
             <li><a href=\"/category/guides/\"{guides}>Guides</a></li>\n\
             <li>More &lt;b&gt;\n<ul>\n<li><a href=\"/recipes/\">Recipes</a></li></ul></li></ul></li>\n\
             </ul>\n</nav>\n"
        )
    };
    let here = " aria-current=\"page\"";
    let server = serve(&site);
    let instead = serve(&failing);
    for (address, expected) in [
        ("/", list(here, "", "")),
        ("/page/2/", list(here, "", "")),
        ("/about/", list("", here, "")),
        ("/category/guides/", list("", "", here)),
        ("/nothing/", list("", "", "")),
    ] {
        let page = server.get(address).text();
        assert!(page.contains(&expected), "{address}: {expected}{page}");
        assert_eq!(instead.get(address).text(), page, "{address}");
        for link in ["/", "/about/", "/category/guides/", "/recipes/"] {
            assert_eq!(server.get(link).status, 200, "{link}");
        }
    }
    assert_eq!(server.get("/feed/").body, feed);

    let hidden = shown(None, &[]);
    settings(
        &hidden,
        "\n[menus]\nmain = [{ item = \"posts/nowhere\", label = \"Hidden\" }]\nend = [{ front_page = true }]\n\
         [menu_locations]\nprimary = \"main\"\nfooter = \"end\"\n",
    );
    for (page, before) in pages(&serve(&hidden)).iter().zip(before) {
        assert_eq!(page.body, before.body);
    }
}

/// How bright the colour `#rrggbb` is, as WCAG 2.2 defines relative luminance.
fn luminance(colour: &str) -> f64 {
    let part = |at: usize| {
        let digits = colour.get(at..at + 2).unwrap();
        let value = f64::from(u8::from_str_radix(digits, 16).unwrap()) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126f64.mul_add(part(1), 0.7152f64.mul_add(part(3), 0.0722 * part(5)))
}

/// Success criteria 1.1.1, 1.3.1, 1.4.3, 1.4.10, 2.4.2, 2.4.4, 2.4.7, and 3.1.1, as far as rules can
/// tell.
#[test]
fn every_page_keeps_the_rules_of_wcag() {
    let site = shown(None, &[]);
    let server = Serving::start(&site, &[]);
    for ((address, ..), page) in ADDRESSES.iter().zip(pages(&server)) {
        let text = page.text();
        assert!(text.starts_with("<!DOCTYPE html>\n<html lang=\"en\">"));
        assert_ne!(between(&text, "<title>", "</title>")[0].trim(), "");
        for (tag, count) in [("<header>", 1), ("<main>", 1), ("<h1>", 1)] {
            assert_eq!(text.matches(tag).count(), count, "{address} {tag}: {text}");
        }
        // No level of headings is left out.
        let levels: Vec<u32> = between(&text, "<h", ">")
            .into_iter()
            .filter_map(|level| level.parse().ok())
            .collect();
        assert_eq!(levels.first(), Some(&1), "{address}");
        assert!(
            levels.windows(2).all(|two| two[1] <= two[0] + 1),
            "{address}"
        );
        for link in between(&text, "<a ", "</a>") {
            let (_, words) = link.split_once('>').unwrap();
            assert!(!words.trim().is_empty(), "{address}: {link}");
        }
        assert_eq!(
            text.matches("<nav").count(),
            text.matches("<nav aria-label=").count()
        );
        assert!(
            !text.contains("<img") && !text.contains("tabindex"),
            "{address}"
        );
        assert!(text.contains("name=\"viewport\" content=\"width=device-width, initial-scale=1\""));
        assert!(text.contains(":focus-visible") && !text.contains("outline: none"));
        for mode in between(&text, ":root {", "}") {
            let colour = |name: &str| {
                let value = between(mode, &format!("--{name}: "), ";")[0];
                luminance(value)
            };
            let behind = colour("page");
            for name in ["text", "quiet", "link"] {
                let front = colour(name);
                let ratio = (front.max(behind) + 0.05) / (front.min(behind) + 0.05);
                assert!(ratio >= 4.5, "{name}: {ratio}");
            }
        }
        assert_eq!(between(&text, ":root {", "}").len(), 2, "light and dark");
        assert!(text.contains("prefers-color-scheme: dark"));
    }
}
