//! Themes show components in their own way (specs/036-content-components US6).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;

use testkit::packages::{Package, modules};

use crate::child::{CHILD, child, show, validated};
use crate::components::{add_shop, commit_texts, plain};
use crate::default_theme::{shown_by_default, test_site};
use crate::extension_load::commit;
use crate::extensions::acme;
use crate::menu_pages::{change, serve};
use crate::process::text;
use crate::searching::post;
use crate::serving::Serving;
use crate::site::{Sandbox, arg};
use crate::site_repository::{Site, assert_status};
use crate::subscribing::subscribed;

/// A component of each sort that has values or an inside, one of them in another.
const BODY: &str = "Before\n\n<acme-shop-notice kind=\"warning\">\n\nMind *this*\n\n\
    <acme-shop-facts time=\"25\" />\n\n</acme-shop-notice>\n\nOn <acme-shop-day on=\"2026-12-26T18:00:00Z\" />, go \
    <acme-shop-button to=\"../pages/about.md\" label=\"a <b>\" />.\n";

/// The forms of the theme, as contracts/host-interface.md has the first.
pub const FORMS: [(&str, &str); 4] = [
    (
        "notice",
        "<aside class=\"notice notice-{{ values.kind }}\">\n{{ inside }}\n</aside>",
    ),
    (
        "facts",
        "<dl><dt>Time</dt><dd>{% if values.time > 20 %}long{% endif %}</dd>{% if values.difficulty %}<dd>odd</dd>{% endif %}</dl>",
    ),
    ("day", "<b>{{ values.on|date(\"%A\") }}</b>"),
    (
        "button",
        "<a class=\"go\" href=\"{{ values.to }}\">{{ values.label }}</a>",
    ),
];

/// What a theme shows with them.
const THEMED: [&str; 4] = [
    "<aside class=\"notice notice-warning\">",
    "<dl><dt>Time</dt><dd>long</dd></dl>",
    "<b>Saturday</b>",
    "<a class=\"go\" href=\"/about/\">a &lt;b&gt;</a>",
];

/// The same in the plain form.
const PLAIN: [&str; 3] = [
    "<strong>Warning</strong>",
    "<li>Time: 25</li>",
    "title=\"a &lt;b&gt;\"",
];

const PAGE: &str = "<!DOCTYPE html>\n<title>x</title>\n<main>{{ found.item.body }}</main>\n";
const FEED: &str = "<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>{{ found.identity }}</id><title>Ours</title>\
    <author><name>x</name></author>\
    <updated>{{ found.updated|atom_date }}</updated>{% for one in found.items %}<entry><id>{{ one.identity }}</id>\
    <title>{{ one.title }}</title><updated>{{ one.date|atom_date }}</updated>\
    <content type=\"html\">{{ one.body }}</content></entry>{% endfor %}</feed>";

/// The file of the form of `name`.
fn file(name: &str) -> String {
    format!("templates/components/acme-shop-{name}.html")
}

/// The theme `id` that shows an item and makes a feed, with `forms`, not signed. It fails for a page.
pub fn theme(id: &str, forms: &[(&str, &str)]) -> Package {
    let answers = [
        r#"{"template":"page","context":{"found":{"$value":"found"}}}"#,
        r#"{"template":"feed.xml","context":{"found":{"$value":"found"}}}"#,
        r#"{"template":"gone"}"#,
    ];
    let routes = ["GET post", "GET feed:atom", "GET fallback"];
    let package = Package::theme(id, "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.8\"")
        .routing(&routes, &modules::answering(&[], &answers))
        .with("templates/page.html", PAGE.as_bytes())
        .with("templates/feed.xml", FEED.as_bytes());
    let forms = forms.iter();
    forms.fold(package, |package, (name, form)| {
        package.with(&file(name), form.as_bytes())
    })
}

/// A site with the components, a post and a page with [`BODY`], and `themes`, of which it shows none.
fn site(themes: &[Package]) -> Site {
    let about = post(1, "About", "", BODY);
    let site = plain(&[("each", BODY)], &[("content/pages/about.md", &about)]);
    add_shop(&site);
    for (at, theme) in (1..).zip(themes) {
        let signed = theme.clone().signed(&acme()).unwrap();
        commit(&site, &format!("acme/theme-{at}"), &signed);
    }
    site
}

/// Has `site` be shown through the theme `at`, and serves it.
pub fn through(site: &Site, at: usize) -> Serving {
    change(site, |settings| {
        let others: Vec<_> = settings
            .lines()
            .filter(|line| !line.starts_with("theme = "))
            .collect();
        let named = format!("[site]\ntheme = \"acme/theme-{at}\"");
        others.join("\n").replacen("[site]", &named, 1) + "\n"
    });
    serve(site)
}

fn has(html: &str, parts: &[&str], what: &str) {
    for part in parts {
        assert!(html.contains(part), "{what}: {part}: {html}");
    }
}

/// Scenarios 1, 2, and 4, FR-023 and FR-024: only the theme's own pages have its forms.
#[test]
fn a_theme_shows_components_in_its_own_way_and_another_in_the_plain_one() {
    let site = site(&[theme("acme/theme-1", &FORMS), theme("acme/theme-2", &[])]);
    let content = fs::read(site.origin.join("content/posts/each.md")).unwrap();
    let mut pages = Vec::new();
    for at in [1, 2, 1] {
        let server = through(&site, at);
        assert_eq!(
            server.report["theme"]["state"], "active",
            "{}",
            server.report
        );
        let page = server.get("/2025/12/28/each/").text();
        let (own, other): (&[&str], &[&str]) = if at == 1 {
            (&THEMED, &PLAIN)
        } else {
            (&PLAIN, &THEMED)
        };
        has(&page, own, "page");
        assert!(other.iter().all(|part| !page.contains(part)), "{page}");
        assert!(page.contains("<p>Mind <em>this</em></p>"), "{page}");
        // The theme has no template for this one, so the built-in page is shown.
        has(&server.get("/about/").text(), &PLAIN, "built-in");
        // Its own feed and the built-in one.
        for path in ["/feed/atom/", "/feed/"] {
            let feed = subscribed(&server.get(path));
            has(&feed.entries.first().unwrap().body, &PLAIN[..2], path);
        }
        let ours = subscribed(&server.get("/feed/atom/")).about.title;
        assert_eq!(ours, "Ours", "{}", server.log());
        pages.push(page);
    }
    assert_eq!(pages.first(), pages.last());
    let after = fs::read(site.origin.join("content/posts/each.md")).unwrap();
    assert_eq!(content, after);
}

/// Scenario 5: everything else of the page is there, and the operator is told.
#[test]
fn a_form_that_does_too_much_work_gives_the_plain_form() {
    let endless =
        "{% for i in range(9999) %}{% for j in range(9999) %}{{ j }}{% endfor %}{% endfor %}";
    let forms = [FORMS[0], ("facts", endless), FORMS[2], FORMS[3]];
    let site = site(&[theme("acme/theme-1", &forms)]);
    let server = through(&site, 1);
    let page = server.get("/2025/12/28/each/").text();
    has(&page, &[THEMED[0], PLAIN[1], THEMED[2], THEMED[3]], "page");
    let log = server.log_with(&["a template failed to render"]);
    has(
        &log,
        &[
            "components/acme-shop-facts",
            "too-much-work",
            "acme/theme-1",
        ],
        "log",
    );
}

/// Scenario 3: a child of the default theme adds a form, and one overrides that of its parent.
#[test]
fn a_child_adds_a_form_and_overrides_that_of_its_parent() {
    let site = shown_by_default(&test_site());
    commit_texts(
        &site,
        &[(
            "content/posts/each.md".to_owned(),
            post(28, "Each", "", BODY.split("\n\nOn").next().unwrap()),
        )],
    );
    add_shop(&site);
    show(
        &site,
        child("").with(&file("notice"), FORMS[0].1.as_bytes()),
    );
    let server = Serving::start(&site, &[]);
    has(
        &server.get("/2025/12/28/each/").text(),
        &[THEMED[0], PLAIN[1]],
        "a child",
    );
    drop(server);
    let (said, _) = validated(&site, 0);
    assert!(!said.contains("component-form-not-used"), "{said}");

    let parent = theme("acme/theme-1", &FORMS);
    let own = Package::child("acme/theme-2", "1.0.0", ("acme/theme-1", "^1"));
    let own = own.with(&file("facts"), b"<i>{{ values.time }}</i>");
    let site = self::site(&[parent, own]);
    let page = through(&site, 2).get("/2025/12/28/each/").text();
    has(&page, &[THEMED[0], "<i>25</i>", THEMED[2]], "both");
}

#[test]
fn a_form_for_a_component_that_the_site_does_not_have_is_told() {
    let forms = [("notise", "x"), FORMS[1]];
    let site = site(&[theme("acme/theme-1", &forms)]);
    drop(through(&site, 1));
    let (said, report) = validated(&site, 0);
    let place = "extensions/acme/theme-1/templates/components/acme-shop-notise.html";
    has(
        &said.replace('\\', "/"),
        &[
            "component-form-not-used",
            place,
            "did you mean `acme-shop-notice`?",
        ],
        "validate",
    );
    let told = report["notices"].as_array().unwrap();
    let codes: Vec<_> = told.iter().map(|one| &one["code"]).collect();
    assert_eq!(codes, ["component-form-not-used"]);
    assert!(!said.contains(CHILD));
}

/// An author tries a form with values of their own.
#[test]
fn theme_render_shows_a_form() {
    let sandbox = Sandbox::new().unwrap();
    let folder = sandbox.work().join("theme");
    theme("acme/theme-1", &FORMS).write(&folder).unwrap();
    let context = "inside = { \"$html\" = \"<p>Mind</p>\" }\n\n[values]\nkind = \"note\"\n";
    fs::write(sandbox.work().join("notice.toml"), context).unwrap();
    let args = [
        "theme",
        "render",
        &arg(&folder),
        "components/acme-shop-notice",
        "--context",
        "notice.toml",
    ];
    let output = sandbox.run(&args, &[]).unwrap();
    assert_status(&output, 0);
    let expected = "<aside class=\"notice notice-note\">\n<p>Mind</p>\n\n</aside>";
    assert_eq!(text(&output.stdout).trim_end(), expected);
}
