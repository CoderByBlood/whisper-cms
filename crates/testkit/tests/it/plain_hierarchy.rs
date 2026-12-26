//! The plain reading of the table is itself right for what is written in the spec.

use testkit::plain_hierarchy::{PlainPage, plain_names};

fn names(shows: &'static str, of: &str, path: &[&str]) -> Vec<String> {
    plain_names(&page(shows, of, path))
}

fn page(shows: &'static str, of: &str, path: &[&str]) -> PlainPage {
    PlainPage {
        shows,
        of: of.to_owned(),
        path: path.iter().map(|slug| (*slug).to_owned()).collect(),
        ..PlainPage::default()
    }
}

#[test]
fn the_names_are_those_of_the_table() {
    assert_eq!(
        names("category", "", &["guides", "boats"]),
        [
            "category-guides/boats",
            "category-boats",
            "category",
            "archive",
            "index"
        ]
    );
    assert_eq!(
        names("item", "recipes", &["soup"]),
        [
            "single-recipes-soup",
            "single-recipes",
            "single",
            "singular",
            "index"
        ]
    );
    let front = PlainPage {
        front: true,
        offered: Some("landing".to_owned()),
        ..page("page", "", &["a"])
    };
    let expected = [
        "front-page",
        "landing",
        "page-a",
        "page",
        "singular",
        "index",
    ];
    assert_eq!(plain_names(&front), expected);
}

#[test]
fn other_letters_are_punycode() {
    // The examples of RFC 3492 §7.1 in small letters, and a word with letters of both kinds.
    for (slug, coded) in [
        ("über", "ber-goa"),
        ("bücher", "bcher-kva"),
        ("他们为什么不说中文", "ihqwcrb4cv8a8dqg056pqjye"),
        (
            "почемужеонинеговорятпорусски",
            "b1abfaaepdrnnbgefbadotcwatmq2g4l",
        ),
    ] {
        assert_eq!(names("page", "", &[slug])[0], format!("page-xn--{coded}"));
    }
}

#[test]
fn a_name_that_no_file_can_have_is_left_out() {
    let deep = ["a"; 8];
    assert_eq!(
        names("tag", "", &deep),
        ["tag-a", "tag", "archive", "index"]
    );
    let long = "a".repeat(200);
    assert_eq!(names("page", "", &[&long]), ["page", "singular", "index"]);
    let device = names("category", "", &["a", "con"]);
    assert_eq!(device[0], "category-con");
    assert_eq!(names("author", "", &["a.xml"])[0], "author");
}
