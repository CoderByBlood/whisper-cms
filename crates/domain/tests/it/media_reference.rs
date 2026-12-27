//! Contract tests of references to media and of media with their texts (specs/037-media-references
//! data-model.md `MediaReference` to `PictureSize`; contracts/configuration.md, *Front matter*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::configuration::InvalidValue;
use domain::content::{ContentTitle, LinkError, LinkTarget, NotOfType, Written};
use domain::html::AddressUse;
use domain::media::{
    Alt, Attachments, Gallery, LibraryName, MediaReference, MediaText, Medium, MediumName,
    PictureSize, Sort,
};
use proptest::prelude::*;

fn library(source: &str, name: &str) -> MediaReference {
    MediaReference::Library(
        LibraryName::new(source).unwrap(),
        MediumName::new(name).unwrap(),
    )
}

fn in_body(written: &str, used: AddressUse) -> Result<LinkTarget, LinkError> {
    LinkTarget::in_file("content/posts/2026/hello.md", written, used)
}

fn read(entries: &[(&'static str, Written<'static>)]) -> Result<Medium, InvalidValue> {
    match Medium::read(&Written::Table(entries.to_vec())) {
        Ok(medium) => Ok(medium),
        Err(NotOfType::Invalid(error)) => Err(error),
        Err(NotOfType::WrongType) => Err(InvalidValue::Media),
    }
}

/// The key that is wrong in the table with `entries`, and what is wrong with it.
fn wrong_key(entries: &[(&'static str, Written<'static>)]) -> (String, InvalidValue) {
    match read(entries) {
        Err(InvalidValue::MediumKey { key, problem }) => (key.to_owned(), *problem),
        other => (format!("{other:?}"), InvalidValue::Media),
    }
}

const FILE: (&str, Written<'static>) = ("file", Written::Text("2026/soup.jpg"));
const FAR: (&str, Written<'static>) = ("file", Written::Text("library:photos/soup"));

#[test]
fn a_reference_has_one_of_three_forms_and_keeps_its_text() {
    for (text, name) in [
        ("2026/soup.jpg", "soup.jpg"),
        ("a b/süß?#%.png", "süß?#%.png"),
        ("library:photos/2026/soup.jpg", "soup.jpg"),
        ("library:p-1/a:b/c?d#e%20", "c?d#e%20"),
        ("https://cdn.example.com/x/a.png?w=1/2#y", "a.png"),
        ("https://cdn.example.com", ""),
        ("https://cdn.example.com/", ""),
    ] {
        let reference = MediaReference::parse(text).unwrap();
        assert_eq!(reference.to_string(), text);
        assert_eq!(reference.file_name(), name, "{text}");
    }
    assert_eq!(
        MediaReference::parse("library:photos/2026/soup.jpg"),
        Ok(library("photos", "2026/soup.jpg"))
    );
}

#[test]
fn what_begins_with_library_and_names_no_medium_is_refused() {
    let long = format!("library:photos/{}", "a".repeat(1025));
    for text in [
        "library:",
        "library:photos",
        "library:photos/",
        "library:/soup.jpg",
        "library:Photos/soup.jpg",
        "Library:photos/soup.jpg",
        "library: photos/soup.jpg",
        "library:1st/soup.jpg",
        "library:photos-/soup.jpg",
        "library:my_photos/soup.jpg",
        "library:photos/../soup.jpg",
        "library:photos/./soup.jpg",
        "library:photos//soup.jpg",
        "library:photos/https://example.com/soup.jpg",
        "library:photos/2026\\soup.jpg",
        "library:photos/a\u{7}.jpg",
        &long,
    ] {
        assert_eq!(
            MediaReference::parse(text),
            Err(InvalidValue::LibraryMedium),
            "{text}"
        );
        for used in [AddressUse::Link, AddressUse::Load] {
            assert!(in_body(text, used).is_err(), "{text}");
        }
    }
    assert!(
        InvalidValue::LibraryMedium
            .to_string()
            .contains("`library:photos/")
    );
}

#[test]
fn addresses_and_paths_are_refused_as_before() {
    for bad in [
        "../secret.png",
        "/etc/passwd",
        "a\\b.png",
        "",
        "a b.png ",
        "media:a.png",
    ] {
        assert!(MediaReference::parse(bad).is_err(), "{bad:?}");
    }
    let scheme = InvalidValue::Scheme {
        allowed: &["https"],
    };
    let long = format!("https://example.com/{}", "a".repeat(2048));
    for (text, error) in [
        ("http://example.com/a.png", scheme),
        (
            "https://user:pw@example.com/a.png",
            InvalidValue::Credentials,
        ),
        ("https://:pw@example.com/a.png", InvalidValue::Credentials),
        ("https://", InvalidValue::Media),
        (" https://example.com/a.png", InvalidValue::Media),
        ("https://example.com/a\nb.png", InvalidValue::Media),
        (
            &long,
            InvalidValue::TooLong {
                max: 2048,
                found: 2068,
            },
        ),
    ] {
        assert_eq!(MediaReference::parse(text), Err(error), "{text}");
    }
    assert!(InvalidValue::Media.to_string().contains("media/"));
}

#[test]
fn names_of_sources_and_media_keep_their_limits() {
    let name = "a".repeat(LibraryName::MAX);
    assert_eq!(LibraryName::new(&name).unwrap().to_string(), name);
    assert!(LibraryName::new(&format!("{name}a")).is_err());
    assert!(LibraryName::new("").is_err());
    let name = "é".repeat(MediumName::MAX / 2);
    assert_eq!(MediumName::new(&name).unwrap().as_str(), name);
    assert_eq!(
        MediumName::new(&format!("{name}a")),
        Err(InvalidValue::TooLong {
            max: 1024,
            found: 1025
        })
    );
}

#[test]
fn a_body_decodes_the_name_and_keeps_an_anchor() {
    for (written, name, suffix) in [
        ("library:photos/2026/soup.jpg", "2026/soup.jpg", ""),
        ("library:photos/a%20b%3F%23%25.jpg", "a b?#%.jpg", ""),
        // The service may tell the two ways of writing an accent apart.
        ("library:photos/cafe%CC%81.jpg", "cafe\u{301}.jpg", ""),
        (" library:photos/talk.mp3#t=10 ", "talk.mp3", "#t=10"),
    ] {
        for used in [AddressUse::Link, AddressUse::Load] {
            let source = LibraryName::new("photos").unwrap();
            let name = MediumName::new(name).unwrap();
            let suffix = suffix.to_owned();
            assert_eq!(
                in_body(written, used),
                Ok(LinkTarget::Library {
                    source,
                    name,
                    suffix
                }),
                "{written}"
            );
        }
    }
    for written in [
        "library:photos/soup.jpg?w=300",
        "library:photos/a%2Fb.jpg",
        "library:photos/%2E%2E/b.jpg",
        "library:photos/a%zz.jpg",
        "LIBRARY:photos/soup.jpg",
        "library:photos#x",
    ] {
        assert_eq!(
            in_body(written, AddressUse::Load),
            Err(LinkError::Library),
            "{written}"
        );
    }
    assert!(LinkError::Library.to_string().contains("`library:`"));
    // A path of a folder with that name is one, as before.
    let folder = in_body("../../../media/library/soup.jpg", AddressUse::Load);
    assert!(matches!(folder, Ok(LinkTarget::Media { .. })));
}

#[test]
fn the_sort_follows_the_ending() {
    for (name, sort) in [
        ("a.jpg", Sort::Picture),
        ("a.svg", Sort::Picture),
        ("a.b.HEIC", Sort::Picture),
        ("a.mp3", Sort::Other),
        ("a.mp4", Sort::Other),
        ("a.pdf", Sort::Other),
        ("a", Sort::Unknown),
        ("a.jpg/b", Sort::Unknown),
        ("a.nothing", Sort::Unknown),
    ] {
        assert_eq!(Sort::of(name), sort, "{name}");
    }
    let of = |text| MediaReference::parse(text).unwrap();
    assert_eq!(
        of("https://example.com/a.png?x=b.mp3").sort(),
        Sort::Picture
    );
    assert_eq!(of("https://example.com/a?x=b.png").sort(), Sort::Unknown);
    assert_eq!(
        of("library:x/a.pdf").media_type().unwrap().name(),
        "application/pdf"
    );
    assert_eq!(of("library:x/a").media_type(), None);
}

#[test]
fn a_medium_is_a_string_or_a_table() {
    let medium = Medium::read(&Written::Text("2026/soup.jpg")).unwrap();
    assert_eq!(medium.reference().to_string(), "2026/soup.jpg");
    assert_eq!(
        (medium.alt(), medium.caption(), medium.name()),
        (&Alt::Missing, None, None)
    );
    let medium = read(&[
        FAR,
        ("alt", Written::Text("  A bowl\r\nof soup ")),
        ("caption", Written::Text("At noon")),
        ("name", Written::Text("The soup")),
        ("width", Written::Integer(4000)),
        ("height", Written::Integer(65535)),
    ])
    .unwrap();
    assert_eq!(medium.alt().text(), Some("A bowl\nof soup"));
    assert_eq!(medium.caption().map(MediaText::as_str), Some("At noon"));
    assert_eq!(medium.name().map(ContentTitle::as_str), Some("The soup"));
    assert_eq!((medium.width(), medium.height()), (Some(4000), Some(65535)));
    assert_eq!(medium.pixels(), PictureSize::new(4000, 65535));
    let decorative = read(&[FILE, ("decorative", Written::Boolean(true))]).unwrap();
    assert_eq!(
        (decorative.alt(), decorative.alt().text()),
        (&Alt::Decorative, None)
    );
    for entries in [
        vec![FILE],
        vec![FILE, ("alt", Written::Text(" \n "))],
        vec![FILE, ("decorative", Written::Boolean(false))],
    ] {
        assert_eq!(read(&entries).unwrap().alt(), &Alt::Missing);
    }
    // An empty text beside it says nothing against it.
    let both = [
        FILE,
        ("alt", Written::Text("")),
        ("decorative", Written::Boolean(true)),
    ];
    assert_eq!(read(&both).unwrap().alt(), &Alt::Decorative);
}

#[test]
fn a_mistake_in_a_table_names_its_key() {
    let long: &'static str = "a".repeat(1001).leak();
    let title: &'static str = "a".repeat(201).leak();
    for (entry, key) in [
        (("file", Written::Integer(1)), "file"),
        (("alt", Written::Boolean(true)), "alt"),
        (("alt", Written::Text(long)), "alt"),
        (("decorative", Written::Text("yes")), "decorative"),
        (("caption", Written::Text("")), "caption"),
        (("caption", Written::Text(long)), "caption"),
        (("name", Written::Text(title)), "name"),
        (("name", Written::Text("a\nb")), "name"),
        (("name", Written::Integer(3)), "name"),
        (("width", Written::Integer(3)), "width"),
        (("height", Written::Integer(3)), "width"),
    ] {
        let entries = if key == "file" {
            vec![entry]
        } else {
            vec![FAR, entry]
        };
        assert_eq!(wrong_key(&entries).0, key);
    }
    assert_eq!(wrong_key(&[]).0, "file");
    let there = ("file", Written::Text("../x"));
    assert!(matches!(
        wrong_key(&[there]).1,
        InvalidValue::RepositoryPath { .. }
    ));
    let both = [
        FILE,
        ("alt", Written::Text("x")),
        ("decorative", Written::Boolean(true)),
    ];
    assert_eq!(wrong_key(&both).0, "decorative");
    for size in [0, -1, 65536] {
        let entries = [
            FAR,
            ("width", Written::Integer(size)),
            ("height", Written::Integer(1)),
        ];
        assert_eq!(wrong_key(&entries).0, "width", "{size}");
        let entries = [
            FAR,
            ("width", Written::Integer(1)),
            ("height", Written::Integer(size)),
        ];
        assert_eq!(wrong_key(&entries).0, "width", "{size}");
    }
    let measured = [
        FILE,
        ("width", Written::Integer(1)),
        ("height", Written::Integer(1)),
    ];
    let (key, problem) = wrong_key(&measured);
    assert_eq!(key, "width");
    assert!(
        problem.to_string().contains("WhisperCMS reads"),
        "{problem}"
    );
    let error = read(&[FAR, ("alt", Written::Text(long))])
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("has a key `alt` that must"), "{error}");
    let unknown = read(&[FILE, ("title", Written::Text("x"))]).unwrap_err();
    assert!(unknown.to_string().contains("`decorative`"), "{unknown}");
    assert_eq!(
        Medium::read(&Written::Integer(1)),
        Err(NotOfType::WrongType)
    );
}

#[test]
fn texts_galleries_and_attachments_keep_their_limits() {
    assert!(MediaText::new(&"é".repeat(MediaText::MAX)).is_ok());
    assert!(MediaText::new(&"é".repeat(MediaText::MAX + 1)).is_err());
    assert_eq!(MediaText::new(" "), Err(InvalidValue::Empty));
    assert_eq!(MediaText::new("a\tb"), Err(InvalidValue::ControlCharacter));
    let one = Medium::new(library("photos", "a"));
    let many = |count| vec![one.clone(); count];
    assert_eq!(Gallery::new(many(200)).unwrap().media().len(), 200);
    assert_eq!(
        Gallery::new(many(201)),
        Err(InvalidValue::TooMany { max: 200 })
    );
    assert_eq!(Attachments::new(many(50)).unwrap().media().len(), 50);
    assert_eq!(
        Attachments::new(many(51)),
        Err(InvalidValue::TooMany { max: 50 })
    );
}

#[test]
fn a_medium_is_made_of_its_parts() {
    let text = MediaText::new("Soup").unwrap();
    let size = PictureSize::new(3, 2).unwrap();
    let title = ContentTitle::new("The soup").unwrap();
    let medium = Medium::new(library("photos", "a"))
        .with_alt(Alt::Text(text.clone()))
        .with_caption(text.clone())
        .with_name(title.clone());
    assert_eq!(
        (medium.caption(), medium.name()),
        (Some(&text), Some(&title))
    );
    let sized = medium.with_pixels(size).unwrap();
    assert_eq!(sized.pixels(), Some(size));
    let turned = size.on_its_side();
    assert_eq!((turned.width(), turned.height()), (2, 3));
    let local = Medium::new(MediaReference::parse("a.jpg").unwrap());
    assert!(local.with_pixels(size).is_err());
}

#[test]
fn a_field_takes_a_picture_for_what_its_author_says() {
    let of = |text| Medium::new(MediaReference::parse(text).unwrap());
    assert!(of("a.png").is_picture());
    assert!(!of("a.mp3").with_alt(Alt::Decorative).is_picture());
    assert!(!of("library:x/a").is_picture());
    assert!(of("library:x/a").with_alt(Alt::Decorative).is_picture());
}

proptest! {
    #[test]
    fn a_reference_is_read_back_and_never_both_local_and_of_a_library(text in "(library:|Library:|media:|https://)?[a-z:/.%?# A-Z]{0,24}") {
        if let Ok(reference) = MediaReference::parse(&text) {
            prop_assert_eq!(reference.to_string(), text.clone());
            let begins = text.starts_with("library:");
            prop_assert_eq!(matches!(reference, MediaReference::Library(..)), begins);
        }
        let _ = in_body(&text, AddressUse::Load);
    }
}
