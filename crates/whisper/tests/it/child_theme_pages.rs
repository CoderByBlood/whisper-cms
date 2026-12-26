//! What visitors see of a child of the default theme (specs/033-child-themes US1, SC-002, SC-003, and
//! contracts/http.md).

use serde_json::json;
use testkit::packages::Package;

use crate::child::{CHILD, child, show};
use crate::default_theme::{DEFAULT, VERSION, add_to, packaged, shown_by_default, test_site};
use crate::extension_load::{commit, told};
use crate::extensions::acme;
use crate::serve::follows_the_schema;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};
use crate::themes::{ADDRESSES, CONTENT, configuration};

/// An address of each kind of page of the test site, and what else a page loads.
const PAGES: [&str; 17] = [
    "/",
    "/page/2/",
    "/2026/12/17/first/",
    "/about/team/",
    "/sail-with-us/",
    "/recipes/soup/",
    "/recipes/",
    "/category/boats/",
    "/category/boats/sails/",
    "/tag/wood/",
    "/topics/weather/",
    "/author/ana/",
    "/2026/12/",
    "/search/?q=one",
    "/nothing/",
    "/assets/site.css",
    "/assets/mode.js",
];

/// The status and the bytes at each of `addresses`, and the cache rules.
fn seen(server: &Serving, addresses: &[&str]) -> Vec<(u16, Option<String>, Vec<u8>)> {
    let all = addresses.iter().map(|address| {
        let reply = server.get(address);
        let cached = reply.header("cache-control").map(str::to_owned);
        (reply.status, cached, reply.body)
    });
    all.collect()
}

#[test]
fn a_child_without_anything_of_its_own_shows_the_pages_of_its_parent() {
    let second = Site::new(ONE);
    let toml = configuration(None);
    let mut files = vec![("site.toml", toml.as_bytes())];
    files.extend(CONTENT.map(|(path, text)| (path, text.as_bytes())));
    second.commit("main", &files);
    add_to(&second);
    let others = ADDRESSES.map(|(address, ..)| address);
    for (site, addresses) in [
        (shown_by_default(&test_site()), PAGES.as_slice()),
        (second, others.as_slice()),
    ] {
        let server = Serving::start(&site, &[]);
        let before = seen(&server, addresses);
        assert_eq!(server.report["theme"]["parent"], json!(null));
        drop(server);
        show(&site, child(""));
        let server = Serving::start(&site, &[]);
        follows_the_schema(&server.report);
        let theme = &server.report["theme"];
        assert_eq!(theme["id"], json!(CHILD));
        assert_eq!(theme["version"], json!("0.1.0"));
        assert_eq!(theme["parent"], json!({"id": DEFAULT, "version": VERSION}));
        for (address, (old, new)) in
            { addresses.iter() }.zip(before.iter().zip(seen(&server, addresses)))
        {
            assert!(*old == new, "{address}");
        }
    }
}

/// US1: a partial, an asset, and a template for one category; nothing else changes.
#[test]
fn a_child_changes_what_it_has_and_nothing_else() {
    let site = shown_by_default(&test_site());
    let server = Serving::start(&site, &[]);
    let before = seen(&server, &PAGES);
    drop(server);
    let theirs = packaged();
    let style = String::from_utf8(theirs.files()["assets/site.css"].clone()).unwrap();
    let style = format!("{style}\nbody {{ color: teal }}\n");
    let own = child("")
        .with("assets/site.css", style.as_bytes())
        .with("templates/parts/footer.html", b"<footer>Ours</footer>\n")
        .with(
            "templates/category-boats.html",
            b"{% extends \"layout\" %}\n{% block main %}<p>All boats</p>{% endblock %}\n",
        );
    show(&site, own);
    let server = Serving::start(&site, &["--development"]);
    let version = |page: &str| {
        let (_, rest) = page.split_once("/assets/site.css?v=").unwrap();
        rest.split_once('"').unwrap().0.to_owned()
    };
    let old = String::from_utf8(before[0].2.clone()).unwrap();
    let old_version = version(&old);
    // Everything of the page but its footer and the address of the style is as before.
    let page = server.get("/recipes/soup/").text();
    let before_soup = String::from_utf8(before[5].2.clone()).unwrap();
    let (head, _) = before_soup.split_once("<footer>").unwrap();
    let head = head.replace(&old_version, &version(&page));
    let (new_head, foot) = page.split_once("<footer>").unwrap();
    assert_eq!(new_head.trim_end(), head.trim_end());
    assert!(foot.starts_with("Ours</footer>"), "{foot}");
    let boats = server.get("/category/boats/");
    assert!(boats.text().contains("<p>All boats</p>"));
    for (address, theme) in [("/category/boats/", CHILD), ("/tag/wood/", DEFAULT)] {
        let reply = server.get(address);
        assert_eq!(reply.header("x-whisper-template-theme"), Some(theme));
    }
    // The address of the asset is another one, and the old one has the new file, for now only.
    assert_ne!(version(&page), old_version);
    let [new, former] = [version(&page), old_version].map(|version| {
        let reply = server.get(&format!("/assets/site.css?v={version}"));
        assert_eq!(reply.text(), style);
        reply.header("cache-control").map(str::to_owned)
    });
    assert_ne!(new, former);
    let script = PAGES
        .iter()
        .position(|one| *one == "/assets/mode.js")
        .unwrap();
    assert!(server.get("/assets/mode.js").body == before[script].2);
    drop(server);
    let server = Serving::start(&site, &[]);
    let reply = server.get("/category/boats/");
    assert_eq!(reply.header("x-whisper-template-theme"), None);
    assert!(!reply.text().contains("harbour"));
}

/// The settings of a child, for its own templates.
#[test]
fn a_template_of_the_child_has_its_own_settings() {
    let site = shown_by_default(&test_site());
    let own = child(
        "[settings.motto]\ntype = \"text\"\ndefault = \"Fair winds\"\n[capabilities.read-settings]\n\
         need = \"required\"\n",
    )
    .with(
        "templates/parts/footer.html",
        b"<footer>{{ settings.motto }}</footer>\n",
    );
    let grants = format!(
        "schema = 1\nkind = \"grants\"\n\n[grants.\"{CHILD}\"]\ncapabilities = [\"read-settings\"]\n"
    );
    site.commit("main", &[("policy/harbour.toml", grants.as_bytes())]);
    show(&site, own);
    let server = Serving::start(&site, &[]);
    follows_the_schema(&server.report);
    let page = server.get("/").text();
    assert!(page.contains("<footer>Fair winds</footer>"), "{page}");
    let settings = server.report["extensions"]["settings"].as_array().unwrap();
    assert!(settings.iter().any(|one| one["extension"] == json!(CHILD)));
}

/// What an operator is told in words.
#[test]
fn the_start_names_the_child_and_its_parent() {
    let site = shown_by_default(&test_site());
    let other = Package::child("acme/spare", "1.0.0", (DEFAULT, "^0.1"));
    let other = other.signed(&acme()).unwrap();
    commit(&site, "acme/spare", &other);
    show(&site, child(""));
    let (said, _) = told(&site);
    assert!(
        said.contains(&format!(
            "theme       acme/harbour 0.1.0, with its parent {DEFAULT} {VERSION}; routes 1;"
        )),
        "{said}"
    );
    assert!(
        said.contains("acme/harbour 0.1.0 (theme, without code)"),
        "{said}"
    );
    assert!(
        said.contains("acme/spare 1.0.0 (theme, not used)"),
        "{said}"
    );
}

/// Research R13: the default theme has a place for a style and one for a logo, which change nothing until a child
/// fills them.
#[test]
fn the_default_theme_has_places_for_a_style_and_a_logo() {
    let site = shown_by_default(&test_site());
    let server = Serving::start(&site, &[]);
    let before = seen(&server, &PAGES);
    drop(server);
    let layout = String::from_utf8(packaged().files()["templates/layout.html"].clone()).unwrap();
    let head = "{#- For a child theme, or a page, that adds a style or a script. #}\n\
                {%- block head %}{% endblock %}\n";
    let brand = "{% block brand %}{{ site.title }}{% endblock %}";
    for part in [head, brand] {
        assert_eq!(layout.matches(part).count(), 1, "{part}");
    }
    let without = layout.replace(head, "").replace(brand, "{{ site.title }}");
    show(
        &site,
        child("").with("templates/layout.html", without.as_bytes()),
    );
    let server = Serving::start(&site, &[]);
    for (address, (old, new)) in PAGES.iter().zip(before.iter().zip(seen(&server, &PAGES))) {
        assert!(*old == new, "{address}");
    }
    drop(server);
    let filled = "{% extends \"parent:layout\" %}\n\
                  {% block head %}\n<link rel=\"stylesheet\" href=\"{{ asset(\"sea.css\") }}\">{% endblock %}\n\
                  {% block brand %}<img src=\"{{ asset(\"boat.svg\") }}\" alt=\"{{ site.title }}\">{% endblock %}\n";
    let own = child("")
        .with("templates/layout.html", filled.as_bytes())
        .with("assets/sea.css", b"body { color: teal }\n")
        .with(
            "assets/boat.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n",
        );
    extension_change(&site, own);
    let server = Serving::start(&site, &[]);
    for address in ["/", "/2026/12/17/first/", "/about/team/", "/nothing/"] {
        let page = server.get(address).text();
        let (head, body) = page.split_once("</head>").unwrap();
        assert!(
            head.contains("<link rel=\"stylesheet\" href=\"/assets/sea.css?v="),
            "{head}"
        );
        assert!(
            body.contains("<a href=\"/\"><img src=\"/assets/boat.svg?v="),
            "{body}"
        );
        assert!(body.contains("alt=\"Sea &amp; Salt\"></a></p>"), "{body}");
        assert!(page.contains("id=\"mode\""), "{page}");
    }
}

/// Puts `package` in the place of the child that `site` shows.
#[expect(clippy::unwrap_used, reason = "a test fails by panicking")]
fn extension_change(site: &Site, package: Package) {
    commit(site, CHILD, &package.signed(&acme()).unwrap());
    assert_status(&site.pull(&[]), 0);
}
