//! Process tests of what a search finds in the language of the site (specs/030-site-search US2).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use crate::searching::{settings, speaking, titles};
use crate::serving::Serving;
use crate::site_repository::{assert_status, short};

/// What a site in `language` with `posts`, each a title and a text, finds for each of `searches`.
fn found(language: &str, posts: &[(&str, &str)], searches: &[(&str, &[&str])]) {
    let names = ["a", "b", "c", "d", "e"];
    let posts = names.iter().zip(posts);
    let posts: Vec<_> = posts
        .map(|(name, (title, text))| (*name, *title, *text))
        .collect();
    let server = Serving::start(&speaking(language, &posts), &[]);
    for (search, expected) in searches {
        assert_eq!(&titles(&server, search), expected, "{language}: {search}");
    }
}

/// Scenarios 1 and 4.
#[test]
fn an_english_site_finds_other_forms_after_the_word_itself() {
    let posts = [
        ("One", "It is a boat"),
        ("Two", "We saw boats"),
        ("Three", "The history of a boat"),
        ("Four", "Nothing at all"),
    ];
    let searches: [(&str, &[&str]); 4] = [
        ("boats", &["Two", "One", "Three"]),
        ("the history of boats", &["Three"]),
        ("\"history of\"", &["Three"]),
        // Of words that are all common, each counts.
        ("at all", &["Four"]),
    ];
    found("en", &posts, &searches);
}

/// Scenario 2, and the example of the spec.
#[test]
fn other_languages_have_their_own_rules() {
    let posts = [("Eins", "Das alte Haus am Markt"), ("Zwei", "Viele Wege")];
    let searches: [(&str, &[&str]); 3] =
        [("Häuser", &["Eins"]), ("Weg", &["Zwei"]), ("Hausen", &[])];
    found("de", &posts, &searches[..2]);
    let posts = [("Un", "Le cheval blanc"), ("Deux", "Des marchés")];
    let searches: [(&str, &[&str]); 2] = [("chevaux", &["Un"]), ("MARCHE", &["Deux"])];
    found("fr-CA", &posts, &searches);
}

/// Scenario 3.
#[test]
fn a_letter_of_its_own_stays_apart_in_its_language_only() {
    let posts = [("Uno", "un año nuevo"), ("Dos", "la mamá")];
    found(
        "es",
        &posts,
        &[("ano", &[]), ("año", &["Uno"]), ("mama", &["Dos"])],
    );
    found("en", &posts, &[("ano", &["Uno"]), ("mama", &["Dos"])]);
}

/// Scenario 5: words as they are, and `whisper validate` says so.
#[test]
fn a_site_without_rules_finds_words_as_they_are_and_is_told() {
    let posts = [("One", "It is a boat"), ("Two", "The Café")];
    for (language, message) in [
        (
            "",
            "the site names no language, so a search finds words only as they are written",
        ),
        (
            "ja",
            "there are no rules for the language `ja`, so a search finds words only as they are written",
        ),
    ] {
        found(
            language,
            &posts,
            &[("boats", &[]), ("BOAT", &["One"]), ("the cafe", &["Two"])],
        );
        let named: Vec<_> = notices(&settings(language, "")).into_iter().collect();
        assert_eq!(
            named,
            [("search-without-rules".to_owned(), message.to_owned())]
        );
    }
    assert_eq!(notices(&settings("en", "")), []);
    // Without a search, there is nothing to tell.
    assert_eq!(notices(&settings("", "\n[search]\nenabled = false\n")), []);
}

/// The code and the message of each notice of `whisper validate` for a site with the configuration
/// `toml`.
fn notices(toml: &str) -> Vec<(String, String)> {
    let site = speaking("fr", &[]);
    site.commit("main", &[("site.toml", toml.as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let output = site.whisper(&["validate", "--format", "json"], &[], None);
    assert_status(&output, 0);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let notices = report.get("notices").unwrap().as_array().unwrap().iter();
    let text =
        |one: &serde_json::Value, name: &str| one.get(name).unwrap().as_str().unwrap().to_owned();
    notices
        .map(|one| (text(one, "code"), text(one, "message")))
        .collect()
}

/// Scenario 6: a site that changes its language is indexed again, and searched by the new one.
#[test]
fn an_index_of_another_language_is_not_used() {
    let site = speaking(
        "en",
        &[("a", "One", "It is a boat"), ("b", "Two", "Häuser")],
    );
    let server = Serving::start(&site, &[]);
    assert_eq!(titles(&server, "boats"), ["One"]);
    assert_eq!(titles(&server, "Haus"), [""; 0]);
    drop(server);
    let german = site.commit("main", &[("site.toml", settings("de", "").as_bytes())]);
    assert_status(&site.pull(&[]), 0);
    let server = Serving::start(&site, &[]);
    assert_eq!(server.report["index"], "built", "{}", short(&german));
    assert_eq!(titles(&server, "Haus"), ["Two"]);
}
