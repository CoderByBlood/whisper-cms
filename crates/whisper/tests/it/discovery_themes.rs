//! Process tests of what themes show of a page's metadata (specs/038-sitemaps-discovery US6, FR-020 to FR-023).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use testkit::conformance::picture_reader::png;
use testkit::packages::{Package, modules};

use crate::child::{child, show};
use crate::default_theme::{add_to, commit_files, copy, shown_by_default, test_site};
use crate::extensions::{Shop, acme};
use crate::serving::Serving;
use crate::site::arg;
use crate::site_repository::{ONE, Site};
use crate::themes::{THEME, everything, shown, theme};

const HOME: &str = "https://example.com";

/// The lines in the head of the page at `path` that search engines and browsers read.
fn lines(server: &Serving, path: &str) -> Vec<String> {
    let page = server.get(path).text();
    let (head, _) = page.split_once("</head>").unwrap();
    let told = ["rel=\"canonical\"", "name=\"robots\"", "icon"];
    let lines = { head.lines() }.filter(|line| told.iter().any(|one| line.contains(one)));
    lines.map(str::to_owned).collect()
}

fn canonical(path: &str) -> String {
    format!("<link rel=\"canonical\" href=\"{HOME}{path}\">")
}

fn robots(rule: &str) -> String {
    format!("<meta name=\"robots\" content=\"{rule}\">")
}

/// The site of the starter with an icon.
fn with_icon(folder: &Path) {
    copy(&test_site(), folder);
    fs::write(folder.join("media/icon.png"), png(512, 512)).unwrap();
    let toml = fs::read_to_string(folder.join("site.toml")).unwrap();
    let toml = toml.replacen("[site]\n", "[site]\nicon = \"icon.png\"\n", 1);
    fs::write(folder.join("site.toml"), toml).unwrap();
}

/// FR-021; the starters show what the default theme shows (`theme_starter.rs`).
#[test]
fn the_default_theme_and_a_child_of_it_show_all_of_it() {
    let folder = tempfile::tempdir().unwrap();
    with_icon(folder.path());
    let site = Site::new(ONE);
    commit_files(&site, folder.path());
    add_to(&site);
    let icon = [
        "<link rel=\"icon\" type=\"image/png\" sizes=\"512x512\" href=\"/media/icon.png\">",
        "<link rel=\"apple-touch-icon\" href=\"/media/icon.png\">",
    ];
    let large = robots("max-image-preview:large");
    let check = |server: &Serving| {
        for path in [
            "/",
            "/page/2/",
            "/2026/12/17/first/",
            "/about/team/",
            "/sail-with-us/",
            "/recipes/",
            "/category/boats/",
            "/author/ana/",
            "/2026/12/",
        ] {
            let expected = [&canonical(path), &large, icon[0], icon[1]];
            assert_eq!(lines(server, &format!("{path}?a=b")), expected, "{path}");
        }
        let search = [&robots("noindex"), icon[0], icon[1]];
        assert_eq!(lines(server, "/search/?q=one"), search);
        assert_eq!(lines(server, "/nothing/"), icon);
    };
    check(&Serving::start(&site, &[]));
    show(&site, child(""));
    check(&Serving::start(&site, &[]));
}

/// A site without an icon has no line about one.
#[test]
fn what_there_is_not_leaves_no_trace() {
    let server = Serving::start(&shown_by_default(&test_site()), &[]);
    assert_eq!(
        lines(&server, "/recipes/"),
        [canonical("/recipes/"), robots("max-image-preview:large")]
    );
}

/// FR-023: byte for byte, and a value of its own keeps its meaning.
#[test]
fn a_theme_from_before_shows_the_same_as_before() {
    let page = "<!DOCTYPE html><html lang=\"en\"><head><title>{{ found.item.title }}</title>\n\
                <link rel=\"canonical\" href=\"/mine/\"></head><body>{{ discovery }}</body></html>\n";
    let answer =
        r#"{"template":"page","context":{"found":{"$value":"found"},"discovery":"Finds"}}"#;
    let own = theme(&["GET fallback"], &modules::answering(&[], &[answer]))
        .with("templates/page.html", page.as_bytes());
    let own = own.signed(&acme()).unwrap();
    let server = Serving::start(&shown(Some(THEME), &[(THEME, &own)]), &[]);
    assert_eq!(
        server.get("/about/").text(),
        "<!DOCTYPE html><html lang=\"en\"><head><title>About &lt;us&gt;</title>\n\
         <link rel=\"canonical\" href=\"/mine/\"></head><body>Finds</body></html>\n"
    );
}

/// contracts/sdk.md: a test has the icon of its site, and can say that search engines are kept out.
#[test]
fn a_test_of_a_theme_has_the_icon_and_can_be_kept_out() {
    let shop = Shop::new();
    let page = "<!DOCTYPE html><html lang=\"en\"><head><title>x</title>\n{{ discovery.head }}\n</head><body></body></html>\n";
    let own: Package = theme(
        &["GET fallback"],
        &modules::answering(&[], &[&everything("page")]),
    )
    .with("templates/page.html", page.as_bytes());
    let project = shop.work().join("project");
    fs::create_dir_all(project.join("tests")).unwrap();
    with_icon(&project.join("tests/site"));
    own.write(&project.join("package")).unwrap();
    let test = |more: &str, parts: &str| {
        format!(
            "\n[[test]]\nname = \"t{more}\"\nmoment = 2026-12-21T09:00:00Z\n{more}\n[[test.step]]\nget = \
             \"/recipes/\"\nexpect.page = [{parts}]\n"
        )
    };
    let icon = "'type=\"image/png\" sizes=\"512x512\" href=\"/media/icon.png\"'";
    let open = test(
        "",
        &format!("{icon}, 'content=\"max-image-preview:large\"'"),
    );
    let kept = test("kept_out = true", "'content=\"noindex, nofollow\"'");
    let file = project.join("tests/pages.toml");
    fs::write(&file, format!("format = 1\nsite = \"site\"\n{open}{kept}")).unwrap();
    let tested = shop.tested(&[&arg(&project)], 0);
    assert!(tested.ends_with("2 tests, 0 failed\n"), "{tested}");
}
