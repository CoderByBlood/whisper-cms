//! The fake of `Answers` gives what it was told to.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};

use application::extensions::RequestFacts;
use application::proposals::BeforePage;
use application::serving::{Answer, AnswerError, Answers, FoundItem, MediaFile};
use domain::content::ContentKind;
use domain::media::MediaType;
use domain::proposal::{Detour, ErrorStatus};
use domain::theme::SitePath;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, Gate, menu_entry, page, plugin_widget};

const NOW: Timestamp = Timestamp::UNIX_EPOCH;

/// What visitors get at `path` with `query`.
fn ask(answers: &FakeAnswers, path: &str, query: Option<&str>) -> Result<Answer, AnswerError> {
    detoured(answers, path, query, None)
}

/// The same, when plugins proposed `detour`.
fn detoured(
    answers: &FakeAnswers,
    path: &str,
    query: Option<&str>,
    detour: Option<&Detour>,
) -> Result<Answer, AnswerError> {
    let asked = || RequestFacts {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: query.map(str::to_owned),
        headers: Vec::new(),
    };
    let before = BeforePage {
        detour: detour.cloned(),
        ..BeforePage::default()
    };
    answers.answer(answers.find(path, None, NOW)?, &before, asked, NOW)
}

#[test]
fn each_path_gets_what_was_set_and_is_remembered() {
    let item = FoundItem {
        kind: ContentKind::Page,
        address: "/a/".to_owned(),
    };
    let answers = FakeAnswers::default()
        .with("/a/", Answer::Malformed)
        .finding("/a/", item.clone())
        .with_file("/media/a.txt", b"bytes", MediaType::UNKNOWN)
        .failing("/fail/")
        .panicking("/panic/");
    assert_eq!(ask(&answers, "/a/", Some("q=1")), Ok(Answer::Malformed));
    let found = |path| answers.find(path, None, NOW).unwrap().item;
    assert_eq!((found("/a/"), found("/b/")), (Some(item), None));
    assert_eq!(ask(&answers, "/b/", None), Ok(Answer::NotFound));
    assert!(matches!(
        ask(&answers, "/fail/", None),
        Err(AnswerError::Index(_))
    ));
    assert!(catch_unwind(AssertUnwindSafe(|| ask(&answers, "/panic/", None))).is_err());
    let Ok(Answer::Media {
        file, media_type, ..
    }) = ask(&answers, "/media/a.txt", None)
    else {
        panic!("no file");
    };
    assert_eq!((file.size, media_type), (5, MediaType::UNKNOWN));
    let mut text = String::new();
    answers
        .open(&file, 0)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "bytes");
    let unknown = MediaFile { size: 9, ..file };
    assert!(matches!(
        answers.open(&unknown, 0),
        Err(AnswerError::Media(_))
    ));
    let asked = answers.asked();
    // The one that failed was not answered.
    assert_eq!(asked.len(), 4);
    assert_eq!(asked[0], ("/a/".to_owned(), Some("q=1".to_owned()), NOW));
}

#[test]
fn a_gate_holds_an_answer_back_until_it_opens() {
    let gate = Gate::default();
    let answers = FakeAnswers::default().waiting("/slow/", &gate);
    std::thread::scope(|scope| {
        let slow = scope.spawn(|| ask(&answers, "/slow/", None));
        gate.reached(1);
        assert!(!slow.is_finished());
        gate.open();
        assert_eq!(slow.join().unwrap(), Ok(page("")));
    });
    assert_eq!(ask(&answers, "/slow/", None), Ok(page("")));
}

#[test]
fn a_detour_is_followed_where_a_page_is() {
    let answers = FakeAnswers::default()
        .with("/a/", page("a"))
        .with("/b/", Answer::Malformed);
    let status = Detour::Status(ErrorStatus::new(410).unwrap());
    let Ok(Answer::Page(gone)) = detoured(&answers, "/a/", None, Some(&status)) else {
        panic!("no page");
    };
    assert_eq!((gone.status, gone.html.as_str()), (410, "missing"));
    let redirect = Detour::Redirect {
        to: SitePath::new("/c/").unwrap(),
        permanent: true,
    };
    let moved = Answer::Detour {
        location: "/c/".to_owned(),
        permanent: true,
        route: None,
    };
    assert_eq!(detoured(&answers, "/a/", None, Some(&redirect)), Ok(moved));
    let other = detoured(&answers, "/b/", None, Some(&redirect));
    assert_eq!(other, Ok(Answer::Malformed));
}

#[test]
fn entries_for_menus_are_told_on_a_page() {
    let answers = FakeAnswers::default()
        .with("/a/", page("a"))
        .with("/b/", Answer::Malformed);
    let before = BeforePage {
        entries: vec![menu_entry("Shop")],
        ..BeforePage::default()
    };
    let ask = |path: &str| {
        let asked = || RequestFacts {
            method: "GET".to_owned(),
            path: path.to_owned(),
            query: None,
            headers: Vec::new(),
        };
        answers.answer(answers.find(path, None, NOW)?, &before, asked, NOW)
    };
    let Ok(Answer::Page(shown)) = ask("/a/") else {
        panic!("no page");
    };
    assert_eq!(shown.html, "aShop");
    assert_eq!(ask("/b/"), Ok(Answer::Malformed));
}

#[test]
#[should_panic(expected = "Err(Value)")]
fn an_entry_without_a_label_fails_the_test() {
    let _ = menu_entry("");
}

#[test]
#[should_panic(expected = "Err(TooLarge)")]
fn a_widget_that_could_not_be_proposed_fails_the_test() {
    let _ = plugin_widget(&"a".repeat(16 * 1_024 + 1));
}
