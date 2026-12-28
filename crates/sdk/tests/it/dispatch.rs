//! The dispatcher: which events reach which handler, and what a failure to read one does
//! (specs/024-extension-sdk data-model.md, *Handler registration*).

use std::cell::Cell;

use whispercms::__private::{Failed, dispatch, panic_line, start};
use whispercms::{
    ContentChange, ContentChanged, ContentResolved, Event, Handlers, Host, Level, Recorder,
    RequestReceived, ResponseAnswering, ResponseSent, SystemStarted, SystemStopping,
};

/// A recorder that counts the reads of the event.
struct Counting {
    recorder: Recorder,
    reads: Cell<usize>,
}

impl Host for Counting {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.recorder.write(level, text)
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        self.reads.set(self.reads.get() + 1);
        self.recorder.read(into)
    }
}

fn counting(recorder: Recorder) -> Counting {
    Counting {
        recorder,
        reads: Cell::new(0),
    }
}

fn length(event: &impl Event) -> i32 {
    i32::try_from(event.to_json().len()).unwrap_or(0)
}

fn handlers() -> Handlers<Counting> {
    Handlers {
        start: Some(|host| {
            let _ = host.info("start");
        }),
        request_received: Some(|request, host| {
            let _ = host.info(&request.path);
        }),
        content_resolved: Some(|content, host| {
            let _ = host.info(&content.address);
        }),
        response_answering: Some(|answer, host| {
            let _ = host.info(&answer.status.to_string());
        }),
        response_sent: Some(|sent, host| {
            let _ = host.info(&sent.bytes.to_string());
        }),
        system_started: Some(|started, host| {
            let _ = host.info(&started.commit);
        }),
        system_stopping: Some(|stopping, host| {
            let _ = host.info(&stopping.commit);
        }),
        content_changed: Some(|changed, host| {
            let _ = host.info(&changed.changes.len().to_string());
        }),
        plugin_events: None,
        endpoints: None,
        services: None,
        sitemap: None,
        sitemap_additions: None,
    }
}

/// Dispatches `event` to `handlers`, and gives the lines and the number of reads.
fn run<E: Event>(
    event: &E,
    handlers: &Handlers<Counting>,
) -> (Result<(), Failed>, Vec<String>, usize) {
    let host = counting(Recorder::new().with_event(event));
    let result = dispatch(&host, E::NUMBER, length(event), handlers);
    let lines = host
        .recorder
        .lines()
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    (result, lines, host.reads.get())
}

#[test]
fn a_handled_event_is_read_once_and_given_to_its_handler() {
    let all = handlers();
    let commit = |commit: &str| commit.to_owned();
    assert_eq!(
        run(&RequestReceived::example("/a"), &all),
        (Ok(()), vec!["/a".to_owned()], 1)
    );
    let content = ContentResolved {
        kind: "post".to_owned(),
        address: "/b".to_owned(),
        cut: Vec::new(),
    };
    assert_eq!(run(&content, &all), (Ok(()), vec!["/b".to_owned()], 1));
    let answer = ResponseAnswering {
        status: 404,
        ..ResponseAnswering::default()
    };
    assert_eq!(run(&answer, &all), (Ok(()), vec!["404".to_owned()], 1));
    let sent = ResponseSent {
        bytes: 9,
        ..ResponseSent::default()
    };
    assert_eq!(run(&sent, &all), (Ok(()), vec!["9".to_owned()], 1));
    let started = SystemStarted {
        commit: commit("c1"),
        cut: Vec::new(),
    };
    assert_eq!(run(&started, &all), (Ok(()), vec!["c1".to_owned()], 1));
    let stopping = SystemStopping {
        commit: commit("c2"),
        cut: Vec::new(),
    };
    assert_eq!(run(&stopping, &all), (Ok(()), vec!["c2".to_owned()], 1));
    let changed = ContentChanged {
        changes: vec![ContentChange::default(); 2],
        ..ContentChanged::default()
    };
    assert_eq!(run(&changed, &all), (Ok(()), vec!["2".to_owned()], 1));
}

#[test]
fn an_event_without_a_handler_makes_no_call() {
    let none = Handlers::NONE;
    assert_eq!(
        run(&RequestReceived::example("/a"), &none),
        (Ok(()), vec![], 0)
    );
    let stopping = SystemStopping::default();
    assert_eq!(run(&stopping, &none), (Ok(()), vec![], 0));
    let host = counting(Recorder::new());
    assert_eq!(dispatch(&host, 7, 10, &handlers()), Ok(()));
    assert_eq!(dispatch(&host, 0, 10, &handlers()), Ok(()));
    assert_eq!((host.reads.get(), host.recorder.lines().len()), (0, 0));
}

#[test]
fn an_event_that_cannot_be_read_is_told_and_fails() {
    let host = counting(Recorder::new().with_event(&SystemStarted::default()));
    assert_eq!(
        dispatch(&host, RequestReceived::NUMBER, -1, &handlers()),
        Err(Failed)
    );
    assert_eq!(
        host.recorder.lines(),
        [(
            Level::Error,
            "`request.received` could not be handled: the event's data is malformed: method is \
             missing"
                .to_owned()
        )]
    );
    assert_eq!(
        host.reads.get(),
        2,
        "a length that is too small is asked for again"
    );
    let out_of_phase = counting(Recorder::new());
    let all = handlers();
    assert_eq!(
        dispatch(&out_of_phase, SystemStarted::NUMBER, 2, &all),
        Err(Failed)
    );
    assert_eq!(
        out_of_phase.recorder.lines(),
        [(
            Level::Error,
            "`system.started` could not be handled: there is no event to read here".to_owned()
        )]
    );
}

#[test]
fn start_calls_its_handler_if_there_is_one() {
    let host = counting(Recorder::new());
    start(&host, &handlers());
    start(&host, &Handlers::NONE);
    assert_eq!(host.recorder.lines(), [(Level::Info, "start".to_owned())]);
}

#[test]
fn a_panic_is_written_with_where_it_happened() {
    assert_eq!(
        panic_line("src/lib.rs", 7, "no"),
        "panicked at src/lib.rs:7: no"
    );
}

/// Those about the sitemap as well (specs/038-sitemaps-discovery contracts/sdk.md).
#[test]
fn a_question_without_a_handler_is_not_even_read() {
    let host = counting(Recorder::new());
    for number in [8, 9, 1_000] {
        assert_eq!(dispatch(&host, number, 10, &handlers()), Ok(()));
    }
    assert_eq!(host.reads.get(), 0);
}
