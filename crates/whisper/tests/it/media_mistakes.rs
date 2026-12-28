//! Mistakes with media are told before visitors meet them (specs/037-media-references US2).

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use domain::extension::Need;
use serde_json::Value;

use crate::components::{add_shop, commit_texts};
use crate::process::text;
use crate::searching::{post, settings};
use crate::serving::Serving;
use crate::settings::{SHARED, file, plugin, site as with_settings};
use crate::site_repository::{ONE, Site, assert_status};

/// A site whose folder `media/` has some files, with `posts`, each its name, more fields, and its body.
fn site(posts: &[(&str, &str, &str)]) -> Site {
    let site = Site::new(ONE);
    let photo = "\n[fields.posts.sound]\ntype = \"media\"\n";
    let mut files = vec![("site.toml".to_owned(), settings("en", photo))];
    files.extend((1..).zip(posts).map(|(day, (name, fields, body))| {
        (
            format!("content/posts/{name}.md"),
            post(day, name, fields, body),
        )
    }));
    commit_texts(&site, &files);
    let media = [
        ("media/2026/soup.jpg", &b"x"[..]),
        ("media/list.pdf", b"x"),
        ("media/.kept/a.mp3", b"x"),
    ];
    site.commit("main", &media);
    site
}

/// Each problem of the JSON report on `site`, as `file:line:column code | help`.
fn problems(site: &Site) -> Vec<String> {
    let output = site.whisper(&["validate", "--format", "json"], &[], None);
    assert_status(&output, 78);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], false);
    let files = report["files"].as_array().unwrap().iter();
    let all = files.flat_map(|file| {
        let path = file["path"].as_str().unwrap().replace('\\', "/");
        let path = path.rsplit_once("repository/").unwrap().1.to_owned();
        let problems = file["problems"].as_array().unwrap().iter();
        problems.map(move |one| {
            let word = |name: &str| one[name].as_str().unwrap().to_owned();
            let (line, column) = (&one["line"], &one["column"]);
            format!("{path}:{line}:{column} {} | {}", word("code"), word("help"))
        })
    });
    all.collect()
}

/// The independent test: one of each sort, each at its place with the way to correct it (scenarios 1 and 2).
#[test]
fn each_sort_of_mistake_is_told_at_its_place() {
    let site = site(&[
        ("body", "", "Go ![Soup](../../media/2026/soop.jpg)\n"),
        (
            "image",
            "featured_image: { file: 2026/Soup.jpg, alt: Soup }\n",
            "Text\n",
        ),
        (
            "sort",
            "gallery: [{ file: list.pdf, alt: Soup }]\n",
            "Text\n",
        ),
        ("hidden", "fields: { sound: .kept/a.mp3 }\n", "Text\n"),
        ("none", "attachments: [2026/other.pdf]\n", "Text\n"),
        (
            "fine",
            "attachments: [list.pdf]\n",
            "[List](../../media/list.pdf)\n",
        ),
    ]);
    assert_status(&site.pull(&[]), 0);
    assert_eq!(
        problems(&site),
        [
            "content/posts/body.md:7:4 unknown-media | did you mean `media/2026/soup.jpg`?",
            "content/posts/hidden.md:6:18 unknown-media | use a file that is no link, and no part of whose path starts \
             with `.`",
            "content/posts/image.md:6:17 unknown-media | write it as the file is named",
            "content/posts/none.md:6:15 unknown-media | add the file to `media/`, or check the path, which starts from \
             `media/`",
            "content/posts/sort.md:6:11 wrong-media | name a picture, such as a `.jpg`, `.png`, or `.svg`; other files \
             can be `attachments`",
        ]
    );
    let output = site.whisper(&["validate"], &[], None);
    assert_status(&output, 78);
    let told = (text(&output.stdout) + &text(&output.stderr)).replace('\\', "/");
    for part in [
        "content/posts/body.md:7:4",
        "there is no such file in `media/`",
        "did you mean `media/2026/soup.jpg`?",
        "differs in capitals",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
}

/// A server that runs goes on, and none starts with such a commit.
#[test]
fn no_server_starts_with_a_mistake_and_one_that_runs_goes_on() {
    let site = site(&[("fine", "", "![Soup](../../media/2026/soup.jpg)\n")]);
    let server = Serving::start(&site, &[]);
    let bad = post(9, "Bad", "", "![Soup](../../media/soup.jpg)\n");
    site.commit("main", &[("content/posts/bad.md", bad.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    assert_eq!(server.get("/2025/12/01/fine/").status, 200);
    assert_eq!(server.get("/2025/12/09/bad/").status, 404);
    drop(server);
    // The next one goes on too, and says what is wrong; one that never served anything does not start.
    let server = Serving::start(&site, &[]);
    assert_eq!(server.get("/2025/12/01/fine/").status, 200);
    assert_eq!(server.get("/2025/12/09/bad/").status, 404);
    let log = server.log().replace('\\', "/");
    assert!(log.contains("content/posts/bad.md:7:1"), "{log}");
    drop(server);
    site.forget_served();
    let output = site.whisper(&["serve"], &[], None);
    assert_status(&output, 78);
    let told = text(&output.stderr).replace('\\', "/");
    assert!(told.contains("content/posts/bad.md:7:1"), "{told}");
}

/// FR-013: what the settings of a plugin name is checked too.
#[test]
fn media_in_settings_are_checked() {
    let tables = "[settings.logo]\ntype = \"media\"\n[settings.partners]\ntype = \"group\"\n\
        [settings.partners.fields.signs]\ntype = \"media\"\nlist = true\n";
    let plugin = plugin("acme/shop", tables, Need::Optional, &["logo"]);
    let site = with_settings(&[("acme/shop", &plugin)], &[]);
    site.commit("main", &[("media/2026/logo.svg", b"<svg/>")]);
    let lines = "logo = \"2026/logo.svg\"\n[[settings.partners]]\nsigns = [\"2026/logo.svg\", \"2026/lgo.svg\"]\n";
    let texts = [(SHARED.to_owned(), file(lines))];
    commit_texts(&site, &texts);
    assert_status(&site.pull(&[]), 0);
    let told = problems(&site);
    assert_eq!(
        told,
        ["settings/acme/shop/settings.toml:6:27 unknown-media | did you mean `2026/logo.svg`?"]
    );
}

/// FR-012: a library that `site.toml` does not name, in what a component is given and in a pattern.
#[test]
fn an_unknown_library_is_told_in_components_and_patterns() {
    let picture = |library: &str| {
        format!("Go.\n\n<acme-shop-picture file=\"library:{library}/boat.jpg\" alt=\"A boat\" />\n")
    };
    let body = picture("photo")
        + "\n<use-pattern name=\"boat\" />\n\n"
        + "<acme-shop-picture file=\"../../media/soup.jpg\" alt=\"Soup\" />\n";
    let site = site(&[("body", "", &body), ("fine", "", &picture("photos"))]);
    add_shop(&site);
    let pattern = "![A boat](library:photoz/boat.jpg)\n".to_owned();
    let toml = settings("en", "\n[library.photos]\nplugin = \"acme/photocloud\"\n");
    commit_texts(
        &site,
        &[
            ("content/patterns/boat.md".to_owned(), pattern),
            ("site.toml".to_owned(), toml),
        ],
    );
    assert_status(&site.pull(&[]), 0);
    let help = "did you mean `library:photos/boat.jpg`?";
    assert_eq!(
        problems(&site),
        [
            format!("content/posts/body.md:9:1 unknown-library | {help}"),
            "content/posts/body.md:13:1 unknown-media | did you mean `media/2026/soup.jpg`?"
                .to_owned(),
            format!("content/patterns/boat.md:1:1 unknown-library | {help}"),
        ]
    );
}
