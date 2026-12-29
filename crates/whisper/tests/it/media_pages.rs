//! Pictures and their texts on the pages of a site (specs/037-media-references US1).

use testkit::conformance::picture_reader::png;
use testkit::packages::{Package, modules};

use crate::default_theme::{shown_by_default, test_site};
use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::moment::before_and_after;
use crate::process::text;
use crate::searching::{asking, post, settings, titles};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

/// The fields of the items here: a picture in each place that has a text, and one that is decorative.
const FIELDS: &str = "featured_image: { file: 2026/soup.png, alt: A \"red\" <bowl> of zanzibar soup }\n\
    fields:\n  photo: { file: chef.jpg, alt: The chef }\n  line: { file: line.svg, decorative: true }\n";

const BODY: &str = "![A pan](../../media/pan.png) and <img src=\"../../media/line.svg\" alt=\"\">\n\n\
    <img src=\"../../media/pan.png\" alt=\"Small\" width=\"40\">\n";

/// What visitors get for the pictures of [`BODY`].
const SHOWN: [&str; 3] = [
    "<img src=\"/media/pan.png\" alt=\"A pan\" width=\"640\" height=\"480\">",
    "<img src=\"/media/line.svg\" alt=\"\">",
    "<img src=\"/media/pan.png\" alt=\"Small\" width=\"40\">",
];

/// What they get for the featured image: its address, text, width, and height.
const FEATURED: &str = "<img src=\"/media/2026/soup.png\" alt=\"A &quot;red&quot; &lt;bowl&gt; of zanzibar soup\" \
    width=\"1234\" height=\"567\"";

/// The files of [`FIELDS`] and [`BODY`].
fn media() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("media/2026/soup.png", png(1234, 567)),
        ("media/pan.png", png(640, 480)),
        ("media/chef.jpg", b"no picture at all".to_vec()),
        ("media/line.svg", b"<svg/>".to_vec()),
    ]
}

/// Commits `files` and the media to `site`.
fn add(site: &Site, files: &[(&str, &str)]) {
    let media = media();
    let mut all: Vec<(&str, &[u8])> = { files.iter() }
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    all.extend(media.iter().map(|(path, bytes)| (*path, bytes.as_slice())));
    site.commit("main", &all);
}

/// The settings of a site whose posts have the fields of [`FIELDS`].
fn site_toml() -> String {
    let field = |name: &str| format!("[fields.posts.{name}]\ntype = \"media\"\n");
    settings("en", &format!("\n{}{}", field("photo"), field("line")))
}

/// A site without a theme, with the post `soup`.
fn plain() -> Site {
    let site = Site::new(ONE);
    let (toml, soup) = (site_toml(), post(2, "Soup", FIELDS, BODY));
    add(
        &site,
        &[("site.toml", &toml), ("content/posts/soup.md", &soup)],
    );
    site
}

/// The independent test on the built-in pages: the item, listings, feeds, and the search.
#[test]
fn built_in_pages_show_each_picture_with_its_text() {
    let site = plain();
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/02/soup/").text();
    for part in SHOWN.iter().chain([&FEATURED]) {
        assert!(page.contains(part), "{part}: {page}");
    }
    let home = server.get("/").text();
    assert!(
        home.contains(FEATURED) && home.contains(" loading=\"lazy\">"),
        "{home}"
    );
    // The text of a feed is whole HTML with whole addresses.
    for feed in ["/feed/", "/feed/atom/"] {
        let feed = server.get(feed).text();
        let picture =
            "&lt;img src=&quot;http://localhost:8080/media/pan.png&quot; alt=&quot;A pan&quot;";
        assert!(feed.contains(picture), "{feed}");
    }
    for (word, found) in [
        ("zanzibar", &["Soup"][..]),
        ("pan", &["Soup"]),
        ("png", &[]),
    ] {
        assert_eq!(titles(&server, word), found, "{word}");
    }
    drop(server);
    let rendered = site.whisper(&["content", "render", "posts/soup"], &[], None);
    assert_status(&rendered, 0);
    let rendered = text(&rendered.stdout);
    for part in SHOWN {
        assert!(rendered.contains(part), "{part}: {rendered}");
    }
}

/// A theme's own template gets all that is known, also of its fields.
#[test]
fn a_theme_shows_each_picture_with_its_text() {
    let page = "<!DOCTYPE html>\n<title>x</title>\n\
        {% for item in found.items|default([found.item]) if item %}{{ item.picture|picture(class=\"top\") }}\n\
        {% for name, medium in item.media|items %}{{ name }}: {{ medium|picture }} {{ medium.type }} {{ medium.size }}\n\
        {% endfor %}{{ item.image }}{% endfor %}{{ found.item.body }}\n";
    let answer = r#"{"template":"page","context":{"found":{"$value":"found"}}}"#;
    let theme = Package::theme("acme/own", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .routing(&["GET fallback"], &modules::answering(&[], &[answer]))
        .with("templates/page.html", page.as_bytes());
    let site = plain();
    let trusted = publishers(&[("acme", &acme())]);
    site.commit("main", &[("policy/acme.toml", trusted.as_bytes())]);
    commit(&site, "acme/own", &theme.signed(&acme()).unwrap());
    let toml = site_toml().replacen("[site]", "[site]\ntheme = \"acme/own\"", 1);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let server = Serving::start(&site, &[]);
    let fields = "line: <img src=\"/media/line.svg\" alt=\"\"> image/svg+xml 6\n\
        photo: <img src=\"/media/chef.jpg\" alt=\"The chef\"> image/jpeg 17\n/media/2026/soup.png";
    for address in ["/", "/2025/12/02/soup/"] {
        let page = server.get(address).text();
        let featured = format!("{FEATURED} class=\"top\">\n{fields}");
        assert!(page.contains(&featured), "{featured}: {page}");
    }
}

#[test]
fn the_default_theme_shows_each_picture_with_its_text() {
    let site = shown_by_default(&test_site());
    let fields = FIELDS.split("fields:").next().unwrap_or_default();
    add(
        &site,
        &[("content/posts/soup.md", &post(2, "Soup", fields, BODY))],
    );
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/02/soup/").text();
    let featured = format!("{FEATURED} class=\"picture\">");
    for part in SHOWN.iter().copied().chain([featured.as_str()]) {
        assert!(page.contains(part), "{part}: {page}");
    }
}

/// FR-028: with an item that visitors do not see, a site gives the same bytes as without it, whatever media it has.
#[test]
fn media_tell_nothing_of_hidden_items() {
    let pages = [
        "/",
        "/2025/12/02/soup/",
        "/feed/",
        &asking("herring"),
        "/2025/12/03/fish/",
    ];
    let answers = |site: &Site| {
        let server = Serving::start(site, &[]);
        pages.map(|page| {
            let reply = server.get(page);
            (reply.status, reply.text())
        })
    };
    let without = answers(&plain());
    let fish = post(
        3,
        "Fish",
        "featured_image: { file: pan.png, alt: A herring }\n",
        "![Herring](../../media/chef.jpg)",
    );
    let later = fish
        .replace("published", "scheduled")
        .replace("2025-", "2999-");
    for hidden in [
        fish.replace("published", "draft"),
        fish.replace("published", "private"),
        later,
    ] {
        let site = plain();
        site.commit("main", &[("content/posts/fish.md", hidden.as_bytes())]);
        assert_eq!(answers(&site), without);
    }
}

/// What is known of a picture is there in a page that is made anew too, as one with a link to an item that visitors
/// see from now on.
#[test]
fn a_body_whose_links_change_keeps_the_sizes_of_its_pictures() {
    let site = plain();
    let body = format!("{BODY}\n[Later](soon.md)\n");
    site.commit(
        "main",
        &[(
            "content/posts/soup.md",
            post(2, "Soup", FIELDS, &body).as_bytes(),
        )],
    );
    before_and_after(
        |moment| {
            let soon = post(3, "Soon", "", "Text\n").replace("published", "scheduled");
            let soon = soon.replace("2025-12-03T00:00:00Z", &moment.to_string());
            site.commit("main", &[("content/posts/soon.md", soon.as_bytes())]);
            // A second try has a repository already, to which the new commit is to come.
            Serving::pulled(&site, &[])
        },
        |server| server.get("/2025/12/02/soup/").text(),
        |page, come| {
            assert_eq!(page.contains(">Later</a>"), come, "{page}");
            for part in SHOWN {
                assert!(page.contains(part), "{part}: {page}");
            }
        },
    );
}
