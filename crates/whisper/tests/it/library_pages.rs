//! Media that a site keeps with services, on its pages (specs/037-media-references US4).

use domain::extension::Need;
use testkit::conformance::picture_reader::png;
use testkit::packages::{Package, modules};

use crate::components::{add, add_shop, commit_texts};
use crate::library::{grant, install, name, provider};
use crate::process::text;
use crate::searching::post;
use crate::serving::Serving;
use crate::site_repository::{ONE, Site, assert_status};

const CLOUD: &str = "acme/photocloud";

const HOST: &str = "regatta.photocloud.example";

/// The settings that let a body play sounds and videos.
const PLAYS: &str = "\n[html.elements]\naudio = [\"src\", \"controls\"]\nvideo = [\"src\", \"controls\", \"poster\"]\n\
    \n[fields.posts.photo]\ntype = \"media\"\n\n[fields.posts.talk]\ntype = \"media\"\n";

const FIELDS: &str = "featured_image: { file: \"library:photos/2026/The start.jpg\", alt: Twelve boats, width: 1200, height: 800 }\n\
    fields:\n  photo: { file: \"library:photos/chef.png\", alt: The chef }\n  talk: { file: \"library:photos/talk.mp3\", name: The talk }\n\
    gallery:\n  - { file: \"library:photos/a.jpg\", alt: A buoy, caption: The buoy }\n  - { file: 2026/pan.png, alt: A pan }\n\
    attachments:\n  - { file: \"library:photos/results.pdf\", name: All results }\n";

const BODY: &str = "![A \"red\" boat](library:photos/2026/red%20boat.jpg) and [the film](library:photos/film.mp4#t=5).\n\n\
    <audio src=\"library:photos/talk.mp3\" controls></audio>\n\n\
    <video src=\"library:photos/film.mp4\" poster=\"library:photos/film.jpg\" controls></video>\n\n\
    <acme-shop-picture file=\"library:photos/shop.jpg\" alt=\"The shop\" />\n\n\
    ![Another pan](../../media/2026/pan.png)\n\nThe end.\n";

/// The attributes of a picture in more widths with `HOST`.
fn widths(name: &str) -> String {
    format!("srcset=\"https://{HOST}/w320/{name} 320w, https://{HOST}/w640/{name} 640w\"")
}

/// A site with a post that has media of `photos` in every place, and a plugin with components.
fn site() -> Site {
    let site = Site::new(ONE);
    add_shop(&site);
    commit_texts(
        &site,
        &[(
            "content/posts/race.md".to_owned(),
            post(2, "Race", FIELDS, BODY),
        )],
    );
    site.commit("main", &[("media/2026/pan.png", &png(640, 480))]);
    site
}

/// [`site`] with the provider, which it grants its host.
fn ready() -> Site {
    let site = site();
    install(&site, CLOUD, "photocloud.example");
    grant(&site, &[(CLOUD, &[HOST])]);
    name(&site, &[("photos", CLOUD, "regatta")], PLAYS);
    site
}

/// A theme of a test that shows all that an item has.
const PAGE: &str = "<!DOCTYPE html>\n<title>x</title>\n{% set item = found.item %}{% if item %}\
    {{ item.picture|picture }}\n{{ item.image }}\n\
    {% for name, medium in item.media|items %}{{ name }}: {{ medium.address }} {{ medium.type }} {{ medium.name }}\n{% endfor %}\
    {% for medium in item.gallery %}gallery: {{ medium|picture }} {{ medium.caption }}{% for one in medium.variants %} {{ one.width }}={{ one.address }}{% endfor %}\n{% endfor %}\
    {% for medium in item.attachments %}attached: {{ medium.address }} {{ medium.name }}\n{% endfor %}\
    {{ item.body }}{% endif %}\n";

/// Lets [`PAGE`] show `site`, whose `photos` is with `plugin`.
fn theme(site: &Site, plugin: &str) {
    let answer = r#"{"template":"page","context":{"found":{"$value":"found"}}}"#;
    let theme = Package::theme("acme/own", "1.0.0")
        .manifest_with("\"^0.3\"", "\"^0.3.14\"")
        .routing(&["GET fallback"], &modules::answering(&[], &[answer]))
        .with("templates/page.html", PAGE.as_bytes());
    add(site, "acme/own", theme);
    let toml = crate::library::naming(&[("photos", plugin, "regatta")], PLAYS);
    let toml = toml.replacen("[site]\n", "[site]\ntheme = \"acme/own\"\n", 1);
    commit_texts(site, &[("site.toml".to_owned(), toml)]);
}

/// Checks that `page` has each of `parts`.
fn has(page: &str, parts: &[String]) {
    for part in parts {
        assert!(page.contains(part), "`{part}` in {page}");
    }
}

/// What visitors get for [`BODY`] on every page.
fn body() -> Vec<String> {
    vec![
        format!(
            "<img src=\"https://{HOST}/2026/red%20boat.jpg\" alt=\"A &quot;red&quot; boat\" {}>",
            widths("2026/red%20boat.jpg")
        ),
        format!("<a href=\"https://{HOST}/film.mp4#t=5\">the film</a>"),
        format!("<audio src=\"https://{HOST}/talk.mp3\" controls=\"\">"),
        format!(
            "<video src=\"https://{HOST}/film.mp4\" poster=\"https://{HOST}/film.jpg\" controls=\"\">"
        ),
        format!("<img src=\"https://{HOST}/shop.jpg\" alt=\"The shop\""),
        "<img src=\"/media/2026/pan.png\" alt=\"Another pan\" width=\"640\" height=\"480\">"
            .to_owned(),
    ]
}

/// The independent test: each place, with a picture, a sound, a video, and a document (scenarios 1 and 5).
#[test]
fn a_medium_of_a_service_is_shown_wherever_a_local_one_could_be() {
    let site = ready();
    let server = Serving::start(&site, &[]);
    let page = server.get("/2025/12/02/race/").text();
    has(&page, &body());
    let featured = format!("<img src=\"https://{HOST}/2026/The%20start.jpg\" alt=\"Twelve boats\"");
    has(&page, std::slice::from_ref(&featured));
    assert!(!page.contains("library:"), "{page}");
    // A feed has whole addresses, and none of the site in front of those of the service.
    let feed = server.get("/feed/").text();
    let picture = format!("&lt;img src=&quot;https://{HOST}/2026/red%20boat.jpg&quot;");
    assert!(feed.contains(&picture), "{feed}");
    assert!(!feed.contains("library:"), "{feed}");
    drop(server);
    let rendered = site.whisper(&["content", "render", "posts/race"], &[], None);
    assert_status(&rendered, 0);
    has(&text(&rendered.stdout), &body());

    theme(&site, CLOUD);
    let page = Serving::pulled(&site, &[]).get("/2025/12/02/race/").text();
    has(&page, &body());
    has(&page, &[featured]);
    let gallery = format!(
        "gallery: <img src=\"https://{HOST}/a.jpg\" alt=\"A buoy\" {}> The buoy 320=https://{HOST}/w320/a.jpg 640=https://{HOST}/w640/a.jpg\n",
        widths("a.jpg")
    );
    let shown = [
        format!("photo: https://{HOST}/chef.png image/png chef.png\n"),
        format!("talk: https://{HOST}/talk.mp3 audio/mpeg The talk\n"),
        gallery,
        "gallery: <img src=\"/media/2026/pan.png\" alt=\"A pan\" width=\"640\" height=\"480\"> \n"
            .to_owned(),
        format!("attached: https://{HOST}/results.pdf All results\n"),
    ];
    has(&page, &shown);
}

/// Scenarios 3 and 4 and FR-020: without the plugin, without its grant, and with a grant for another host, there are only
/// words, and the rest of the page.
#[test]
fn without_a_usable_provider_there_are_only_the_words() {
    let site = site();
    name(&site, &[("photos", CLOUD, "regatta")], PLAYS);
    theme(&site, CLOUD);
    let check = |why: &str| {
        let server = Serving::pulled(&site, &[]);
        let page = server.get("/2025/12/02/race/");
        assert_eq!(page.status, 200);
        let page = page.text();
        for part in [
            "Twelve boats",
            "A \"red\" boat",
            "the film",
            "The shop",
            "The end.",
            "A buoy",
            "All results",
            "<img src=\"/media/2026/pan.png\" alt=\"Another pan\"",
        ] {
            assert!(page.contains(part), "`{part}` in {page}");
        }
        for part in ["library:", "photocloud", "2026/The", ".mp4", "shop.jpg"] {
            assert!(!page.contains(part), "`{part}` in {page}");
        }
        let log = server.log_with(&["media of a library cannot be shown"]);
        let told = format!("`photos`, which 1 item uses, as {why}");
        assert!(log.contains(&told), "{told}: {log}");
    };
    check("the plugin is not installed");
    install(&site, CLOUD, "photocloud.example");
    check("the policy does not grant `serve-media`");
    grant(&site, &[(CLOUD, &["other.example"])]);
    check(&format!("the policy does not grant the host `{HOST}`"));
    let damaged = provider(CLOUD, "1.0.0", "photocloud.example", Need::Required);
    commit_texts(
        &site,
        &[(
            format!("extensions/{CLOUD}/extension.toml"),
            damaged.text("extension.toml") + "# changed\n",
        )],
    );
    check("the plugin cannot be used");
}

/// SC-005: the provider of 200 items is taken away, and comes back, without a change of content.
#[test]
fn two_hundred_items_outlive_their_provider() {
    let site = Site::new(ONE);
    let posts = (300..500).map(|n| {
        let body = format!("Before **w{n}**.\n\n![Boat {n}](library:photos/{n}.jpg)\n\nAfter.\n");
        let text = post(1, &format!("P{n}"), "", &body);
        (format!("content/posts/p{n}.md"), text)
    });
    commit_texts(&site, &posts.collect::<Vec<_>>());
    name(&site, &[("photos", CLOUD, "regatta")], "");
    let check = |shown: bool| {
        let server = Serving::pulled(&site, &[]);
        for n in 300..500 {
            let page = server.get(&format!("/2025/12/01/p{n}/"));
            assert_eq!(page.status, 200, "{n}");
            let page = page.text();
            has(
                &page,
                &[
                    format!("<strong>w{n}</strong>"),
                    format!("Boat {n}"),
                    "After.".to_owned(),
                ],
            );
            let address = format!("https://{HOST}/{n}.jpg");
            assert_eq!(page.contains(&address), shown, "{page}");
            assert!(!page.contains("library:"), "{page}");
        }
    };
    check(false);
    install(&site, CLOUD, "photocloud.example");
    grant(&site, &[(CLOUD, &[HOST])]);
    check(true);
    // Not granted, and later granted again.
    grant(&site, &[(CLOUD, &["other.example"])]);
    check(false);
    grant(&site, &[(CLOUD, &[HOST])]);
    check(true);
}

/// FR-021 and scenario 6: two sources of one plugin and one of another, then the first with another service, and a new
/// version with other addresses.
#[test]
fn a_source_moves_to_another_service_without_a_change_of_content() {
    let site = Site::new(ONE);
    let body = "![A](library:photos/a.jpg)\n\n![B](library:old-photos/b.jpg)\n\n[C](library:sounds/c.mp3)\n";
    commit_texts(
        &site,
        &[("content/posts/all.md".to_owned(), post(1, "All", "", body))],
    );
    install(&site, CLOUD, "photocloud.example");
    install(&site, "acme/sound", "sound.example");
    let archive = "archive.photocloud.example";
    grant(
        &site,
        &[
            (CLOUD, &[HOST, archive, "regatta.newer.example"]),
            ("acme/sound", &["regatta.sound.example"]),
        ],
    );
    let page = |sources: &[(&str, &str, &str)]| {
        name(&site, sources, "");
        Serving::pulled(&site, &[]).get("/2025/12/01/all/").text()
    };
    let old = ("old-photos", CLOUD, "archive");
    let sounds = ("sounds", "acme/sound", "regatta");
    let shown = page(&[("photos", CLOUD, "regatta"), old, sounds]);
    let b = format!("src=\"https://{archive}/b.jpg\"");
    let c = "href=\"https://regatta.sound.example/c.mp3\"".to_owned();
    has(
        &shown,
        &[
            format!("src=\"https://{HOST}/a.jpg\""),
            b.clone(),
            c.clone(),
        ],
    );
    let shown = page(&[("photos", "acme/sound", "regatta"), old, sounds]);
    let a = "src=\"https://regatta.sound.example/a.jpg\"".to_owned();
    has(&shown, &[a, b, c.clone()]);
    // The index is made anew, as finished pages have the addresses of the version before.
    add(
        &site,
        CLOUD,
        provider(CLOUD, "2.0.0", "newer.example", Need::Required),
    );
    let shown = page(&[("photos", CLOUD, "regatta"), old, sounds]);
    let a = "src=\"https://regatta.newer.example/a.jpg\"".to_owned();
    has(&shown, &[a, c]);
    assert!(!shown.contains("photocloud.example"), "{shown}");
}

/// FR-022: a service also makes the smaller forms of the pictures in `media/`, with the whole address of each.
#[test]
fn a_service_offers_variants_of_the_pictures_of_the_site() {
    let site = ready();
    name(
        &site,
        &[("photos", CLOUD, "regatta")],
        &format!("{PLAYS}\n[media]\nvariants = \"photos\"\n"),
    );
    let page = Serving::start(&site, &[]).get("/2025/12/02/race/").text();
    let at = "http%3A%2F%2Flocalhost%3A8080%2Fmedia%2F2026%2Fpan.png";
    // It is 640 pixels wide, so that width is the file itself.
    let shown = format!(
        "<img src=\"/media/2026/pan.png\" alt=\"Another pan\" \
         srcset=\"https://{HOST}/of/w320/{at} 320w, /media/2026/pan.png 640w\" width=\"640\" height=\"480\">"
    );
    has(&page, &[shown]);
}

/// FR-018: the server has no service to call, and pages do not wait for one: this host does not exist.
#[test]
fn the_server_never_calls_the_service() {
    let site = ready();
    let server = Serving::start(&site, &[]);
    assert_eq!(server.get("/2025/12/02/race/").status, 200);
    let log = server.log();
    assert!(!log.contains("outbound") && !log.contains(HOST), "{log}");
}
