//! Contract tests of the texts of pictures (specs/037-media-references FR-007 to FR-010, FR-013).

use crate::media_site::{Site, front, told};

/// What is told of an item whose front matter has `fields` and whose body is `body`, on a site with some files.
fn of(fields: &str, body: &str) -> Vec<String> {
    let site = Site::new(&[("content/recipes/2026/a.md", &front(fields, body))]);
    let site = site.with(&[
        "soup.jpg",
        "talk.mp3",
        "IMG_1.jpg",
        "route.pdf",
        "odd.zzz",
        "a b.jpg",
    ]);
    told(&site.check())
}

#[test]
fn a_picture_without_a_text_is_told_with_both_ways_to_put_it_right() {
    let help = "write `{ file = \"soup.jpg\", alt = \"What it shows\" }`, or `decorative = true` in place of `alt` if \
                it tells a reader nothing";
    let told =
        format!("recipes/2026/a.md:2 missing-alt the picture `soup.jpg` has no text | {help}");
    for (field, count) in [
        ("featured_image = \"soup.jpg\"", 1),
        ("featured_image = { file = \"soup.jpg\" }", 1),
        ("featured_image = { file = \"soup.jpg\", alt = \"  \" }", 1),
        (
            "featured_image = { file = \"soup.jpg\", decorative = false }",
            1,
        ),
        ("gallery = [\"soup.jpg\", \"soup.jpg\"]", 2),
        ("[fields]\nphoto = \"soup.jpg\"", 1),
        (
            "featured_image = { file = \"soup.jpg\", alt = \"Soup\" }",
            0,
        ),
        (
            "featured_image = { file = \"soup.jpg\", decorative = true }",
            0,
        ),
        ("gallery = []", 0),
        ("attachments = [\"soup.jpg\", \"talk.mp3\"]", 0),
        ("[fields]\nphoto = \"talk.mp3\"", 0),
        ("[fields]\nphoto = \"odd.zzz\"", 0),
        (
            "[fields]\nphoto = { file = \"https://example.com/a\", name = \"A\" }",
            0,
        ),
        (
            "[fields]\nphoto = { file = \"https://example.com/a\", decorative = true }",
            0,
        ),
    ] {
        assert_eq!(of(field, ""), vec![told.clone(); count], "{field}");
    }
}

/// The advice is in the form of the file.
#[test]
fn the_advice_for_yaml_is_yaml() {
    // The front matter of these sites is read as TOML, whatever stands around it.
    let text = front("featured_image = \"soup.jpg\"", "").replace("+++", "---");
    let site = Site::new(&[("content/recipes/2026/a.md", &text)]).with(&["soup.jpg"]);
    let told = told(&site.check()).concat();
    let help = "write `{ file: \"soup.jpg\", alt: \"What it shows\" }`, or `decorative: true` in place of `alt`";
    assert!(told.contains(help), "{told}");
}

#[test]
fn a_list_of_media_says_how_many_it_can_have() {
    let many = |name: &str, count: usize| {
        let one = "{ file = \"soup.jpg\", alt = \"Soup\" }";
        of(&format!("{name} = [{}]", vec![one; count].join(", ")), "")
    };
    for (name, most) in [("gallery", 200), ("attachments", 50)] {
        assert_eq!(many(name, most), [""; 0]);
        let told = many(name, most + 1);
        assert_eq!(told.len(), 1, "{told:?}");
        let help = format!("| keep at most {most}");
        assert!(told.concat().ends_with(&help), "{told:?}");
    }
}

#[test]
fn a_medium_without_a_known_ending_has_to_say_what_it_is() {
    assert_eq!(
        of("[fields]\nphoto = \"https://example.com/a\"", ""),
        [
            "recipes/2026/a.md:2 missing-alt the picture `https://example.com/a` has no text | write `{ file = \
          \"https://example.com/a\", alt = \"What it shows\" }`, or `decorative = true` in place of `alt` if it tells a \
          reader nothing; if it is no picture, give it a `name`"
        ]
    );
    // Where only pictures can be, it is one.
    let found = of("featured_image = \"https://example.com/a\"", "");
    assert!(
        found
            .iter()
            .all(|one| one.contains("missing-alt") && !one.contains("`name`")),
        "{found:?}"
    );
    assert_eq!(found.len(), 1);
}

#[test]
fn only_pictures_can_be_a_featured_image_or_in_a_gallery() {
    let help =
        "name a picture, such as a `.jpg`, `.png`, or `.svg`; other files can be `attachments`";
    for (field, place, name) in [
        (
            "featured_image = \"route.pdf\"",
            "`featured_image`",
            "route.pdf",
        ),
        ("gallery = [\"talk.mp3\"]", "each of `gallery`", "talk.mp3"),
        (
            "featured_image = \"odd.zzz\"",
            "`featured_image`",
            "odd.zzz",
        ),
        (
            "featured_image = { file = \"https://example.com/x/a.mp4?b\", alt = \"A\" }",
            "`featured_image`",
            "a.mp4",
        ),
    ] {
        let told = format!(
            "recipes/2026/a.md:2 wrong-media {place} must be a picture, and `{name}` is none | {help}"
        );
        assert_eq!(of(field, ""), [told], "{field}");
    }
}

#[test]
fn a_picture_in_a_body_needs_a_text_too() {
    let help = "write what it shows, as in `![A bowl of soup](…)`; or `<img src=\"…\" alt=\"\">` if it tells a reader \
                nothing";
    let told = format!("recipes/2026/a.md:8 missing-alt the picture has no text | {help}");
    for (body, wrong) in [
        ("Words\n![](../../../media/soup.jpg)\n", true),
        ("Words\n![  ](../../../media/soup.jpg)\n", true),
        ("Words\n<img src=\"/media/soup.jpg\">\n", true),
        ("Words\n<img src=\"/media/soup.jpg\" alt=\"\">\n", false),
        ("Words\n![Soup](../../../media/soup.jpg)\n", false),
    ] {
        let expected: Vec<_> = wrong.then(|| told.clone()).into_iter().collect();
        assert_eq!(of("excerpt = \"A\"", body), expected, "{body}");
    }
    let pattern = Site::new(&[(
        "content/patterns/p.md",
        "a\n![](https://example.com/a.jpg)\n",
    )]);
    let found = told_of_pattern(&pattern);
    assert_eq!(
        found,
        format!("patterns/p.md:2 missing-alt the picture has no text | {help}")
    );
}

fn told_of_pattern(site: &Site) -> String {
    told(&site.check()).concat()
}

#[test]
fn the_text_in_a_body_has_the_limit_of_front_matter() {
    let body = |count: usize| format!("![{}](/media/soup.jpg)\n", "é".repeat(count));
    assert_eq!(of("excerpt = \"A\"", &body(1000)), Vec::<String>::new());
    let found = of("excerpt = \"A\"", &body(1001));
    assert_eq!(
        found,
        [
            "recipes/2026/a.md:7 invalid-value the text of the picture has 1001 characters; the most is 1000 | say in short \
          what it shows, and put the rest into the text beside it"
        ]
    );
}

#[test]
fn a_text_that_is_only_the_name_of_the_file_is_noticed() {
    let named = |line: u32| {
        format!(
            "notice recipes/2026/a.md alt-is-file-name the text of the picture in `content/recipes/2026/a.md` at line \
             {line}, column 1 is the name of its file"
        )
    };
    for (field, noticed) in [
        (
            "featured_image = { file = \"soup.jpg\", alt = \"Soup.jpg\" }",
            true,
        ),
        (
            "featured_image = { file = \"IMG_1.jpg\", alt = \"img_1\" }",
            true,
        ),
        (
            "featured_image = { file = \"https://example.com/a-1.jpg\", alt = \"a-1\" }",
            true,
        ),
        // A plain word may well be what it shows.
        (
            "featured_image = { file = \"soup.jpg\", alt = \"Soup\" }",
            false,
        ),
    ] {
        let expected: Vec<_> = noticed.then(|| named(2)).into_iter().collect();
        assert_eq!(of(field, ""), expected, "{field}");
    }
    for (body, noticed) in [
        ("![soup.jpg](../../../media/soup.jpg)", true),
        ("![a b.jpg](../../../media/a%20b.jpg)", true),
        ("![x_1](https://example.com/x_1.png)", true),
        ("![x_1](/media/x_1.png)", false),
        ("![Soup](../../../media/soup.jpg)", false),
    ] {
        let expected: Vec<_> = noticed.then(|| named(7)).into_iter().collect();
        assert_eq!(of("excerpt = \"A\"", body), expected, "{body}");
    }
}

#[test]
fn a_link_with_nothing_but_a_decorative_picture_is_noticed() {
    let site = Site::new(&[(
        "content/recipes/2026/a.md",
        &front("excerpt = \"A\"", "alone\n"),
    )]);
    let found = told(&site.check_with_a_picture_alone());
    assert_eq!(
        found,
        [
            "notice recipes/2026/a.md link-without-name a decorative picture is all there is in the link in \
          `content/recipes/2026/a.md` at line 9, column 5, so nobody can hear where it leads"
        ]
    );
}
