//! Contract tests of whether the files in `media/` that content names are there (specs/037-media-references FR-012,
//! research R4).

use std::path::PathBuf;

use crate::media_site::{Site, front, told};
use crate::support::abs;

/// What is told of an item with `fields` and `body` on a site whose folder `media/` has `media`.
fn of(fields: &str, body: &str, media: &[&str]) -> Vec<String> {
    let site = Site::new(&[("content/recipes/2026/a.md", &front(fields, body))]);
    told(&site.with(media).check())
}

#[test]
fn a_file_that_is_not_there_is_told_in_every_place() {
    let help = "add the file to `media/`, or check the path, which starts from `media/`";
    let told =
        format!("recipes/2026/a.md:2 unknown-media there is no such file in `media/` | {help}");
    for field in [
        "featured_image = { file = \"gone.jpg\", alt = \"A\" }",
        "gallery = [{ file = \"gone.jpg\", alt = \"A\" }]",
        "attachments = [\"gone.pdf\"]",
        "[fields]\nphoto = \"gone.mp3\"",
    ] {
        assert_eq!(of(field, "", &[]), std::slice::from_ref(&told), "{field}");
    }
    let help = "add the file to `media/`, or check the path, which starts from this file's folder";
    let told =
        format!("recipes/2026/a.md:7 unknown-media there is no such file in `media/` | {help}");
    for body in [
        "![A](../../../media/gone.jpg)",
        "[A](../../../media/gone.pdf#page=2)",
    ] {
        assert_eq!(
            of("excerpt = \"A\"", body, &[]),
            std::slice::from_ref(&told),
            "{body}"
        );
    }
    // An address of the site is not looked at, as before.
    assert_eq!(
        of("excerpt = \"A\"", "![A](/media/gone.jpg)", &[]),
        Vec::<String>::new()
    );
}

#[test]
fn the_name_that_was_meant_is_given() {
    let file = |name: &str| format!("attachments = [\"{name}\"]");
    let wrong = |name: &str, media: &[&str]| {
        let found = of(&file(name), "", media).concat();
        found
            .trim_start_matches("recipes/2026/a.md:2 unknown-media ")
            .to_owned()
    };
    let there = "there is no such file in `media/` | did you mean";
    for (name, media, told) in [
        (
            "2026/Soup.jpg",
            &["2026/soup.jpg"][..],
            "the file is `2026/soup.jpg`, which differs in capitals | write it as the file is named".to_owned(),
        ),
        ("2026/soop.jpg", &["2026/soup.jpg", "soop.pdf"], format!("{there} `2026/soup.jpg`?")),
        // Somewhere else, or written from the top of the repository.
        ("soup.jpg", &["2026/b/SOUP.jpg", "2026/c/soup.jpg"], format!("{there} `2026/b/SOUP.jpg`?")),
        ("media/2026/a.jpg", &["2026/a.jpg", "1/a.jpg"], format!("{there} `2026/a.jpg`?")),
        // Of another folder only the same name is meant.
        (
            "2026/soop.jpg",
            &["2025/soup.jpg", "2026/x/soup.jpg", "2026/zebra.png"],
            "there is no such file in `media/` | add the file to `media/`, or check the path, which starts from \
             `media/`"
                .to_owned(),
        ),
    ] {
        assert_eq!(wrong(name, media), told, "{name}");
    }
    let body = of(
        "excerpt = \"A\"",
        "![A](../../../media/soop.jpg)",
        &["soup.jpg"],
    )
    .concat();
    assert!(body.ends_with("did you mean `media/soup.jpg`?"), "{body}");
}

/// A similar name is looked for only so often, so that a site with thousands of wrong names is checked in time.
#[test]
fn a_similar_name_is_given_for_the_first_hundred() {
    // Of one file at most 50 problems are told.
    let body = "![A](../../../media/soop.jpg)\n\n".repeat(34);
    let text = front("excerpt = \"A\"", &body);
    let files =
        ["a", "b", "c"].map(|name| (format!("content/recipes/2026/{name}.md"), text.as_str()));
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let told = told(&Site::new(&files).with(&["soup.jpg"]).check());
    let meant = told.iter().map(|one| one.contains("did you mean"));
    let meant: Vec<_> = meant.collect();
    assert_eq!(meant, [[true; 100].as_slice(), &[false; 2]].concat());
}

/// What is no name of a medium at all is told as such.
#[test]
fn what_names_no_medium_is_told_with_the_forms_it_can_have() {
    let form =
        "write `library:`, the name of a source in `site.toml`, `/`, and the name of the medium";
    for field in [
        "attachments = [\"library:photos\"]",
        "[fields]\nphoto = \"library:photos\"",
    ] {
        let told = with_libraries(field, "", &[]).concat();
        assert!(told.contains(form), "{field}: {told}");
    }
    let told = with_libraries("featured_image = { file = 1, alt = \"A\" }", "", &[]);
    assert_eq!(told.len(), 1, "{told:?}");
    let told = with_libraries("featured_image = \"../a.jpg\"", "", &[]).concat();
    assert!(told.contains("`library:photos/2026/photo.jpg`"), "{told}");
    // It begins as a medium of a library does, and leads to none.
    let told = with_libraries("excerpt = \"A\"", "[A](library/a.pdf)", &[]);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told.concat().contains("did you mean"), "{told:?}");
}

#[test]
fn accents_are_the_same_however_they_are_stored() {
    let field = "attachments = [\"caf\u{e9}.pdf\", \"cafe\u{301}.pdf\"]";
    for stored in ["caf\u{e9}.pdf", "cafe\u{301}.pdf"] {
        assert_eq!(
            of(field, "[a](../../../media/cafe%CC%81.pdf)", &[stored]),
            Vec::<String>::new()
        );
    }
}

#[test]
fn what_visitors_do_not_get_is_told() {
    let told_of = "recipes/2026/a.md:2 unknown-media visitors do not get this file | use a file that is no link, and no \
                   part of whose path starts with `.`";
    for name in [".hidden.pdf", ".kept/a.pdf"] {
        assert_eq!(
            of(&format!("attachments = [\"{name}\"]"), "", &[name]),
            [told_of],
            "{name}"
        );
    }
    let field = front("attachments = [\"link.pdf\"]", "");
    let site = Site::new(&[("content/recipes/2026/a.md", &field)]).with_link("link.pdf");
    assert_eq!(told(&site.check()), [told_of]);
}

#[test]
fn the_folder_is_listed_once_and_only_if_a_file_is_named_and_no_file_is_read() {
    let media = PathBuf::from(abs("/site/media"));
    let some = "attachments = [\"a.pdf\", \"b.pdf\"]";
    for (fields, body, listed) in [
        (some, "[a](../../../media/a.pdf)", 1),
        ("excerpt = \"A\"", "[a](../../../media/a.pdf)", 1),
        (
            "attachments = [\"https://example.com/a.pdf\"]",
            "[a](/media/a.pdf)",
            0,
        ),
    ] {
        let site = Site::new(&[
            ("content/recipes/2026/a.md", &front(fields, body)),
            ("content/recipes/2026/b.md", &front(fields, body)),
        ]);
        let site = site.with(&["a.pdf", "b.pdf"]);
        assert_eq!(told(&site.check()), Vec::<String>::new());
        assert_eq!(site.listed(&media), listed, "{fields}");
        assert!(!site.read_below(&media));
    }
}

/// What is told of an item with `fields` and `body` on a site with the libraries `photos` and `podcasts`, and the files
/// `media`.
fn with_libraries(fields: &str, body: &str, media: &[&str]) -> Vec<String> {
    let site = Site::new(&[("content/recipes/2026/a.md", &front(fields, body))]);
    let site = site.with(media).naming(&["photos", "podcasts"]);
    told(&site.check())
}

/// FR-012 and FR-015: in every place, and nothing of one that the site names, whatever its plugin does.
#[test]
fn a_library_that_the_site_does_not_name_is_told_in_every_place() {
    let help = "did you mean `library:photos/a b.jpg`?";
    for (field, line) in [
        (
            "featured_image = { file = \"library:NAME/a b.jpg\", alt = \"A\" }",
            2,
        ),
        (
            "gallery = [{ file = \"library:NAME/a b.jpg\", alt = \"A\" }]",
            2,
        ),
        ("attachments = [\"library:NAME/a b.jpg\"]", 2),
        (
            "[fields]\nphoto = { file = \"library:NAME/a b.jpg\", alt = \"A\" }",
            2,
        ),
    ] {
        let of = |name: &str| with_libraries(&field.replace("NAME", name), "", &[]);
        assert_eq!(of("photos"), Vec::<String>::new());
        let expected = format!(
            "recipes/2026/a.md:{line} unknown-library `site.toml` names no library `photo` | {help}"
        );
        assert_eq!(of("photo"), [expected], "{field}");
    }
    for body in [
        "![A](library:NAME/a%20b.jpg)",
        "[A](library:NAME/a%20b.jpg#x)",
    ] {
        let of = |name: &str| with_libraries("excerpt = \"A\"", &body.replace("NAME", name), &[]);
        assert_eq!(of("photos"), Vec::<String>::new());
        let expected = format!(
            "recipes/2026/a.md:7 unknown-library `site.toml` names no library `photo` | {help}"
        );
        assert_eq!(of("photo"), [expected], "{body}");
    }
}

/// FR-012: what a wrong name of a library, or of a file that is with one, was meant to be.
#[test]
fn a_library_and_the_folder_are_not_mixed_up() {
    let front = |name: &str, media: &[&str]| {
        let found = with_libraries(&format!("attachments = [\"{name}\"]"), "", media).concat();
        found.trim_start_matches("recipes/2026/a.md:2 ").to_owned()
    };
    let body = |name: &str, media: &[&str]| {
        let found = with_libraries("excerpt = \"A\"", &format!("[A]({name})"), media).concat();
        found.trim_start_matches("recipes/2026/a.md:7 ").to_owned()
    };
    let found = [
        front("library:old/a.pdf", &[]),
        front("library:old/a.pdf", &["old/a.pdf"]),
        front("library/photos/a.pdf", &[]),
        front("library/old/a.pdf", &[]),
        front("media:photos/a.pdf", &[]),
        body("library:old/a.pdf", &["old/a.pdf"]),
        body("../../../media/library/photos/a.pdf", &[]),
        body("library/photos/a.pdf", &[]),
        body("media:photos/a.pdf", &[]),
    ];
    let photos = "did you mean `library:photos/a.pdf`?";
    let unknown = "unknown-library `site.toml` names no library `old`";
    let gone = "unknown-media there is no such file in `media/`";
    let add = "add the file to `media/`, or check the path, which starts from";
    let form = "must be `library:`, the name that `site.toml` gives a source, `/`, and the name of the medium with the \
                service";
    let expected = [
        format!(
            "{unknown} | name it in `site.toml`: `[library.old]`, and below it the plugin, as in `plugin = \
             \"acme/photocloud\"`"
        ),
        format!("{unknown} | for the file in `media/`, write `old/a.pdf`"),
        format!("{gone} | {photos}"),
        format!("{gone} | {add} `media/`"),
        format!(
            "invalid-value `attachments[1]` {form}, such as `library:photos/2026/photo.jpg` (found `media:photos/a.pdf`) \
             | {photos}"
        ),
        format!("{unknown} | for the file in `media/`, write `media/old/a.pdf`"),
        format!("{gone} | {add} this file's folder"),
        format!(
            "bad-link the address is a relative path that is neither a content file nor in `media/` | {photos}"
        ),
        format!("bad-link the address {form} | {photos}"),
    ];
    assert_eq!(found, expected);
}
