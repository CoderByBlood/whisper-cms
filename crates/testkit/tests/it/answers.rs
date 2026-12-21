//! The fake of `Answers` gives what it was told to.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};

use application::serving::{Answer, AnswerError, Answers, MediaFile};
use domain::media::MediaType;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, Gate};

const NOW: Timestamp = Timestamp::UNIX_EPOCH;

#[test]
fn each_path_gets_what_was_set_and_is_remembered() {
    let answers = FakeAnswers::default()
        .with("/a/", Answer::Malformed)
        .with_file("/media/a.txt", b"bytes", MediaType::UNKNOWN)
        .failing("/fail/")
        .panicking("/panic/");
    assert_eq!(
        answers.answer("/a/", Some("q=1"), NOW),
        Ok(Answer::Malformed)
    );
    assert_eq!(answers.answer("/b/", None, NOW), Ok(Answer::NotFound));
    assert!(matches!(
        answers.answer("/fail/", None, NOW),
        Err(AnswerError::Index(_))
    ));
    assert!(catch_unwind(AssertUnwindSafe(|| answers.answer("/panic/", None, NOW))).is_err());
    let Ok(Answer::Media { file, media_type }) = answers.answer("/media/a.txt", None, NOW) else {
        panic!("no file");
    };
    assert_eq!((file.size, media_type), (5, MediaType::UNKNOWN));
    let mut text = String::new();
    answers
        .open(&file)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "bytes");
    let unknown = MediaFile { size: 9, ..file };
    assert!(matches!(answers.open(&unknown), Err(AnswerError::Media(_))));
    let asked = answers.asked();
    assert_eq!(asked.len(), 5);
    assert_eq!(asked[0], ("/a/".to_owned(), Some("q=1".to_owned()), NOW));
}

#[test]
fn a_gate_holds_an_answer_back_until_it_opens() {
    let gate = Gate::default();
    let answers = FakeAnswers::default().waiting("/slow/", &gate);
    std::thread::scope(|scope| {
        let slow = scope.spawn(|| answers.answer("/slow/", None, NOW));
        gate.reached(1);
        assert!(!slow.is_finished());
        gate.open();
        assert_eq!(slow.join().unwrap(), Ok(Answer::NoTheme { item: None }));
    });
    assert_eq!(
        answers.answer("/slow/", None, NOW),
        Ok(Answer::NoTheme { item: None })
    );
}
