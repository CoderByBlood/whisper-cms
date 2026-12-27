//! What plugins and themes decide about the sitemap: how the questions of the host reach their handlers, and
//! what the host is answered (specs/038-sitemaps-discovery contracts/sdk.md and host-interface.md).

use std::cell::RefCell;

use whispercms::__private::{Failed, dispatch};
use whispercms::sitemap::{Addition, Entry, Kind};
use whispercms::theme::{Item, Site};
use whispercms::{Host, Level, Recorder};

/// Leaves out the tags, what the title of an item says, and what this version does not know.
fn keep(entry: &Entry, host: &impl Host) -> bool {
    let item = host.site().entry_text(entry).unwrap_or_default();
    let hidden = item.is_some_and(|item| item.title == "Hidden");
    let _ = host.info(&format!(
        "{:?} {} {:?} {:?}",
        entry.kind, entry.address, entry.changed, entry.items
    ));
    !hidden && !matches!(entry.kind, Kind::Term(_) | Kind::Other(_))
}

/// 2,001 addresses.
fn more(_: &impl Host) -> Vec<Addition> {
    let address = |number: u32| Addition::at(&format!("/{number}/"));
    let mut all: Vec<_> = (0..2_000).map(address).collect();
    all.push(Addition::at("/shop/").changed("2026-12-01T00:00:00Z"));
    all
}

mod plugin {
    whispercms::plugin! {
        sitemap: super::keep,
        sitemap_additions: super::more,
    }
}

mod theme {
    use whispercms::theme::{Answer, Request, Site};

    fn any(_: &Request, _: &impl Site) -> Answer {
        Answer::page("index")
    }

    fn keep(entry: &whispercms::sitemap::Entry, _: &impl Site) -> bool {
        entry.address != "/gone/"
    }

    whispercms::theme! {
        sitemap: keep,
        fallback: any,
        sitemap_additions: super::more,
    }
}

/// A host that asks a question about the sitemap.
struct Asking {
    question: &'static str,
    recorder: Recorder,
    lookups: RefCell<Vec<String>>,
}

impl Host for Asking {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.recorder.write(level, text)
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        if let Some(room) = into.get_mut(..self.question.len()) {
            room.copy_from_slice(self.question.as_bytes());
        }
        i32::try_from(self.question.len()).unwrap_or(-1)
    }

    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        let text = String::from_utf8_lossy(lookup).into_owned();
        self.lookups.borrow_mut().push(text);
        self.recorder.write_lookup(lookup)
    }

    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        self.recorder.read_lookup(into)
    }

    fn write_sitemap(&self, answer: &[u8]) -> i32 {
        self.recorder.write_sitemap(answer)
    }
}

fn asking(question: &'static str) -> Asking {
    Asking {
        question,
        recorder: Recorder::new(),
        lookups: RefCell::default(),
    }
}

impl Asking {
    /// What it was answered.
    fn answers(&self) -> Vec<String> {
        let answers = self.recorder.answers().into_iter();
        answers
            .map(|answer| String::from_utf8_lossy(&answer).into_owned())
            .collect()
    }

    fn lines(&self) -> Vec<String> {
        let lines = self.recorder.lines().into_iter();
        lines.map(|(_, line)| line).collect()
    }
}

const ENTRIES: &str = r#"{"entries":[
    {"kind":"front","address":"/"},
    {"kind":"item","type":"post","address":"/a/","changed":"2026-12-26T10:00:00Z","new":1},
    {"kind":"listing","type":"post","address":"/blog/","items":2},
    {"kind":"term","type":"tags","address":"/tag/sails/","items":1},
    {"kind":"author","address":"/author/ana/","items":3},
    {"kind":"added","address":"/shop/"},
    {"kind":"later","address":"/later/"}
]}"#;

#[test]
fn the_handler_is_asked_about_each_entry_and_what_it_leaves_out_is_told_once() {
    let host = asking(ENTRIES);
    let handlers = plugin::__whispercms_handlers();
    assert_eq!(dispatch(&host, 8, 0, &handlers), Ok(()));
    assert_eq!(host.answers(), [r#"{"leave_out":[3,6]}"#]);
    assert_eq!(
        host.lines(),
        [
            "Front / None None",
            r#"Item("post") /a/ Some("2026-12-26T10:00:00Z") None"#,
            r#"Listing("post") /blog/ None Some(2)"#,
            r#"Term("tags") /tag/sails/ None Some(1)"#,
            "Author /author/ana/ None Some(3)",
            "Added /shop/ None None",
            r#"Other("later") /later/ None None"#,
        ]
    );
    let lookups = host.lookups.borrow();
    assert_eq!(lookups[1], r#"{"shown":{"entry":1},"text":true}"#);
    assert_eq!(lookups.len(), 7);
}

#[test]
fn nothing_is_told_when_everything_stays() {
    let host = asking(r#"{"entries":[{"kind":"front","address":"/"}]}"#);
    let handlers = plugin::__whispercms_handlers();
    assert_eq!(dispatch(&host, 8, 200, &handlers), Ok(()));
    assert_eq!(host.answers(), [""; 0]);
}

#[test]
fn what_is_added_is_told_in_parts_of_a_thousand() {
    let handlers = theme::__whispercms_handlers::<Recorder>();
    assert!(handlers.sitemap.is_some() && handlers.sitemap_additions.is_some());
    let handlers = plugin::__whispercms_handlers();
    let part = |question| {
        let host = asking(question);
        assert_eq!(dispatch(&host, 9, 20, &handlers), Ok(()));
        host.answers().concat()
    };
    let first = part(r#"{"number":0}"#);
    assert!(
        first.starts_with(r#"{"add":[{"address":"/0/"},"#),
        "{first}"
    );
    assert!(first.ends_with(r#"{"address":"/999/"}],"more":true}"#));
    assert!(part(r#"{"number":1}"#).ends_with(r#""/1999/"}],"more":true}"#));
    assert_eq!(
        part(r#"{"number":2}"#),
        r#"{"add":[{"address":"/shop/","changed":"2026-12-01T00:00:00Z"}],"more":false}"#
    );
    assert_eq!(part(r#"{"number":3}"#), "");
}

#[test]
fn a_question_that_cannot_be_read_is_told_and_fails() {
    let handlers = plugin::__whispercms_handlers();
    for (number, name) in [(8, "sitemap.entries"), (9, "sitemap.additions")] {
        let host = asking("{}");
        assert_eq!(dispatch(&host, number, 2, &handlers), Err(Failed));
        let line = host.lines().concat();
        assert!(
            line.contains(&format!("`{name}` could not be handled: the event's data")),
            "{line}"
        );
        assert_eq!(
            dispatch(&host, number, 2, &whispercms::Handlers::NONE),
            Ok(())
        );
        assert_eq!(host.lines().len(), 1);
    }
}

/// A host of before.
struct Old;
impl Host for Old {
    fn write(&self, _: Level, _: &str) -> i32 {
        0
    }
    fn read(&self, _: &mut [u8]) -> i32 {
        -1
    }
}

#[test]
fn a_handler_is_tested_with_the_item_of_its_entry() {
    let entry = Entry::new(Kind::Item("post".to_owned()), "/a/");
    let hidden = Item {
        title: "Hidden".to_owned(),
        ..Item::default()
    };
    let host = Recorder::new().with_shown(hidden.clone());
    assert_eq!(host.site().entry_item(&entry), Ok(Some(hidden)));
    assert!(!keep(&entry, &host));
    assert!(keep(&entry, &Recorder::new()));
    // A host of before takes no answer.
    assert_eq!(Old.write_sitemap(b"{}"), -2);
    assert_eq!(theme::__whispercms_routes::<Recorder>().len(), 1);
}

impl Site for Asking {
    fn read_request(&self, _: &mut [u8]) -> i32 {
        -1
    }
    fn read_found(&self, _: &mut [u8]) -> i32 {
        -1
    }
    fn read_asset(&self, _: &str, _: &mut [u8]) -> i32 {
        -3
    }
    fn answer(&self, _: &[u8]) -> i32 {
        0
    }
}

#[test]
fn the_handlers_of_a_theme_are_asked_as_those_of_a_plugin() {
    let handlers = theme::__whispercms_handlers::<Asking>();
    let host = asking(
        r#"{"entries":[
        {"kind":"front","address":"/"},{"kind":"added","address":"/gone/"}
    ]}"#,
    );
    assert_eq!(dispatch(&host, 8, 0, &handlers), Ok(()));
    assert_eq!(host.answers(), [r#"{"leave_out":[1]}"#]);
    let host = asking(r#"{"number":2}"#);
    assert_eq!(dispatch(&host, 9, 0, &handlers), Ok(()));
    assert!(host.answers().concat().contains("/shop/"));
}
