//! Galleries and attachments on the pages of items (specs/037-media-references US3).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fmt::Write as _;

use testkit::conformance::picture_reader::png;
use testkit::packages::{Package, modules};

use crate::accessibility::{Element, elements};
use crate::default_theme::add_to;
use crate::extension_load::commit;
use crate::extensions::acme;
use crate::library::{grant, install, naming};
use crate::process::text;
use crate::searching::{post, settings};
use crate::serving::Serving;
use crate::site_repository::{ONE, Site};

/// Twelve pictures would say no more than these: local ones, one of them twice, one of a library, one of a library
/// that nothing provides, and one that is decorative.
const FIELDS: &str = "gallery:\n\
    \x20 - { file: start.png, alt: The start, caption: \"At <nine>\" }\n\
    \x20 - { file: \"library:photos/2026/buoy.jpg\", alt: The buoy }\n\
    \x20 - { file: start.png, alt: The start again }\n\
    \x20 - { file: \"library:gone/finish.jpg\", alt: The finish }\n\
    \x20 - { file: line.svg, decorative: true }\n\
    attachments:\n\
    \x20 - { file: results.pdf, name: Results, caption: Of all classes }\n\
    \x20 - song.mp3\n\
    \x20 - \"library:photos/film.mp4\"\n\
    \x20 - \"library:gone/map.pdf\"\n";

/// The texts of the pictures of [`FIELDS`] that have an address, in their order.
const SHOWN: [(&str, &str); 4] = [
    ("/media/start.png", "The start"),
    (
        "https://regatta.photocloud.example/2026/buoy.jpg",
        "The buoy",
    ),
    ("/media/start.png", "The start again"),
    ("/media/line.svg", ""),
];

/// A site with a post, a page, and an item of a type of its own that have [`FIELDS`], and a post with an empty
/// gallery.
fn site() -> Site {
    let site = Site::new(ONE);
    install(&site, "acme/photocloud", "photocloud.example");
    grant(
        &site,
        &[("acme/photocloud", &["regatta.photocloud.example"])],
    );
    let sources = [
        ("photos", "acme/photocloud", "regatta"),
        ("gone", "acme/gone", "regatta"),
    ];
    let toml = naming(&sources, "\n[types.races]\nname = \"Races\"\n");
    let item = post(2, "Regatta", FIELDS, "All about it.\n");
    let page = "---\ntitle: The club\nauthor: ana\nstatus: published\n";
    let page = format!("{page}{FIELDS}---\nAll about it.\n");
    let empty = post(3, "Empty", "gallery: []\nattachments: []\n", "Nothing.\n");
    let (start, sound) = (png(1200, 800), vec![b'x'; 2_500_000]);
    let files: [(&str, &[u8]); 9] = [
        ("site.toml", toml.as_bytes()),
        ("content/posts/regatta.md", item.as_bytes()),
        ("content/races/regatta.md", item.as_bytes()),
        ("content/pages/club.md", page.as_bytes()),
        ("content/posts/empty.md", empty.as_bytes()),
        ("media/start.png", &start),
        ("media/line.svg", b"<svg/>"),
        ("media/results.pdf", &[b'x'; 12_345]),
        ("media/song.mp3", &sound),
    ];
    site.commit("main", &files);
    site
}

/// The addresses of the items with [`FIELDS`].
const ITEMS: [&str; 3] = ["/2025/12/02/regatta/", "/club/", "/races/regatta/"];

/// The address and the text of each picture of `page`, in their order.
fn pictures(page: &str) -> Vec<(String, String)> {
    let all = elements(page).into_iter().filter(|one| one.name == "img");
    let of = |one: &Element, name| one.get(name).unwrap().to_owned();
    all.map(|one| (of(&one, "src"), of(&one, "alt"))).collect()
}

/// What a visitor reads in each entry of the last list of the main part of `page`.
fn last_list(page: &str) -> Vec<String> {
    let main = page.split_once("<main").unwrap().1;
    let main = main.split_once("</article>").unwrap().0;
    let list = main.rsplit_once("<ul>").unwrap().1;
    let list = format!("<ul>{}</ul>", list.split_once("</ul>").unwrap().0);
    let entries = elements(&list).into_iter().filter(|one| one.name == "li");
    entries.map(|one| one.read()).collect()
}

/// The pages of items show both, in the author's order; `listing` shows neither.
fn shows(server: &Serving, sorts: [&str; 3]) {
    for address in ITEMS {
        let page = server.get(address).text();
        let expected = SHOWN.map(|(file, alt)| (file.to_owned(), alt.to_owned()));
        assert_eq!(pictures(&page), expected, "{address}: {page}");
        for part in [
            "<figcaption>At &lt;nine&gt;</figcaption>",
            "<figure>The finish</figure>",
            " width=\"1200\" height=\"800\"",
            "<a href=\"/media/results.pdf\">Results</a>",
            "<a href=\"/media/song.mp3\">song.mp3</a>",
            "<a href=\"https://regatta.photocloud.example/film.mp4\">film.mp4</a>",
        ] {
            assert!(page.contains(part), "{part}: {page}");
        }
        assert!(
            !page.contains("library:") && !page.contains(">map.pdf</a>"),
            "{page}"
        );
        let [pdf, sound, video] = sorts;
        let entries = [
            format!("Results ({pdf}, 12 KB)Of all classes"),
            format!("song.mp3 ({sound}, 2.5 MB)"),
            format!("film.mp4 ({video})"),
            format!("map.pdf ({pdf})"),
        ];
        assert_eq!(last_list(&page), entries, "{address}: {page}");
    }
    for address in ["/", "/races/", "/2025/12/03/empty/"] {
        let page = server.get(address).text();
        assert_eq!(pictures(&page), [], "{address}: {page}");
        assert!(!page.contains("results.pdf"), "{address}: {page}");
    }
}

#[test]
fn built_in_pages_show_galleries_and_attachments() {
    let server = Serving::start(&site(), &[]);
    shows(&server, ["application/pdf", "audio/mpeg", "video/mp4"]);
}

#[test]
fn the_default_theme_shows_galleries_and_attachments() {
    let site = site();
    let toml = site.git.run(&site.origin, &["show", "main:site.toml"]);
    let toml = toml
        .unwrap()
        .replacen("[site]\n", "[site]\ntheme = \"whispercms/default\"\n", 1);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    add_to(&site);
    let server = Serving::start(&site, &[]);
    shows(&server, ["PDF", "sound", "video"]);
    drop(server);
    let told = site.whisper(&["validate"], &[], None);
    let told = text(&told.stderr);
    assert!(told.contains("library-not-usable"), "{told}");
    assert!(!told.contains("media-not-shown"), "{told}");
}

/// A theme of one's own finds everything that is known of each medium, and one that names none of it is told of it
/// when the site is checked (scenario 3).
#[test]
fn a_theme_gets_all_that_is_known_and_may_leave_it_out() {
    let site = site();
    let answer = r#"{"template":"page","context":{"found":{"$value":"found"}}}"#;
    let theme = |template: &str| {
        Package::theme("acme/own", "1.0.0")
            .manifest_with("\"^0.3\"", "\"^0.3.14\"")
            .routing(&["GET fallback"], &modules::answering(&[], &[answer]))
            .with("templates/page.html", template.as_bytes())
            .signed(&acme())
            .unwrap()
    };
    let toml = site.git.run(&site.origin, &["show", "main:site.toml"]);
    let toml = toml
        .unwrap()
        .replacen("[site]\n", "[site]\ntheme = \"acme/own\"\n", 1);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    let whole = "{% for one in found.item.gallery %}[{{ one.name }}|{{ one.type }}|{{ one.size }}|{{ one.width }}|\
        {{ one.decorative }}|{{ one.variants|length }}]{% endfor %}\
        {% for one in found.item.attachments %}[{{ one.name }}|{{ one.type }}|{{ one.size }}|{{ one.alt }}]{% endfor %}";
    commit(&site, "acme/own", &theme(whole));
    let server = Serving::start(&site, &[]);
    let page = server.get(ITEMS[0]).text();
    assert_eq!(
        page,
        "[start.png|image/png|41|1200|False|0][buoy.jpg|image/jpeg|||False|2][start.png|image/png|41|1200|False|0]\
         [finish.jpg|image/jpeg|||False|0][line.svg|image/svg+xml|6||True|0]\
         [Results|application/pdf|12345|][song.mp3|audio/mpeg|2500000|][film.mp4|video/mp4||][map.pdf|application/pdf||]"
    );
    drop(server);

    commit(&site, "acme/own", &theme("<p>{{ found.item.title }}</p>"));
    let server = Serving::pulled(&site, &[]);
    assert_eq!(server.get(ITEMS[0]).text(), "<p>Regatta</p>");
    drop(server);
    let told = site.whisper(&["validate"], &[], None);
    let told = text(&told.stderr);
    assert_eq!(told.matches("media-not-shown").count(), 2, "{told}");
}

/// The most that an item may have (FR-004), all of it on one page.
#[test]
fn two_hundred_pictures_and_fifty_attachments_are_shown() {
    let site = Site::new(ONE);
    let mut fields = String::from("gallery:\n");
    for number in 0..200 {
        let _ = writeln!(fields, "  - {{ file: a.png, alt: Picture {number} }}");
    }
    fields.push_str("attachments:\n");
    for number in 0..50 {
        let _ = writeln!(fields, "  - {{ file: a.png, name: File {number} }}");
    }
    let item = post(2, "Much", &fields, "Text\n");
    let picture = png(300, 200);
    let toml = settings("en", "");
    let files: [(&str, &[u8]); 3] = [
        ("site.toml", toml.as_bytes()),
        ("content/posts/much.md", item.as_bytes()),
        ("media/a.png", &picture),
    ];
    site.commit("main", &files);
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/02/much/").text();
    let texts = (0..200).map(|number| format!("Picture {number}"));
    let shown = pictures(&page).into_iter().map(|(_, alt)| alt);
    assert!(shown.eq(texts), "{page}");
    assert_eq!(last_list(&page).len(), 50, "{page}");
}
