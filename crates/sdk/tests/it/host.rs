//! The commands and their results, through a host of the test's own and through `Recorder`
//! (specs/024-extension-sdk data-model.md, *Commands*; contracts/sdk-rust.md).

use std::cell::{Cell, RefCell};

use whispercms::__private::dispatch;
use whispercms::{
    Event, Handlers, Host, Level, LogError, ReadError, Recorder, RequestReceived, SystemStarted,
};

/// Returns what it is told to, and records what it was given.
struct Scripted {
    written: i32,
    data: Option<Vec<u8>>,
    lines: RefCell<Vec<(Level, String)>>,
    reads: Cell<usize>,
}

impl Scripted {
    fn new(written: i32, data: Option<&[u8]>) -> Self {
        Self {
            written,
            data: data.map(<[u8]>::to_vec),
            lines: RefCell::default(),
            reads: Cell::new(0),
        }
    }
}

impl Host for Scripted {
    fn write(&self, level: Level, text: &str) -> i32 {
        self.lines.borrow_mut().push((level, text.to_owned()));
        self.written
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        self.reads.set(self.reads.get() + 1);
        let Some(data) = &self.data else {
            return -1;
        };
        if let Some(room) = into.get_mut(..data.len()) {
            room.copy_from_slice(data);
        }
        i32::try_from(data.len()).unwrap_or(i32::MAX)
    }
}

#[test]
fn each_result_of_writing_a_line_is_typed() {
    for (code, expected) in [
        (0, Ok(())),
        (1, Err(LogError::Denied)),
        (2, Err(LogError::OverLimit)),
    ] {
        let host = Scripted::new(code, None);
        assert_eq!(host.log(Level::Info, "a"), expected);
        assert_eq!(host.debug("b"), expected);
        assert_eq!(host.info("c"), expected);
        assert_eq!(host.warning("d"), expected);
        assert_eq!(host.error("e"), expected);
        let levels: Vec<_> = host
            .lines
            .borrow()
            .iter()
            .map(|(level, _)| *level)
            .collect();
        assert_eq!(
            levels,
            [
                Level::Info,
                Level::Debug,
                Level::Info,
                Level::Warning,
                Level::Error
            ]
        );
    }
    let codes = [Level::Debug, Level::Info, Level::Warning, Level::Error].map(Level::code);
    assert_eq!(codes, [0, 1, 2, 3]);
    assert_eq!(
        LogError::OverLimit.to_string(),
        "the invocation wrote as many lines as it may"
    );
    assert_eq!(
        LogError::Denied.to_string(),
        "the site does not grant `log`"
    );
}

#[test]
fn reading_the_event_decodes_it_or_says_why_not() {
    let host = Scripted::new(0, Some(br#"{"commit":"abc"}"#));
    assert_eq!(
        host.event::<SystemStarted>().map(|started| started.commit),
        Ok("abc".to_owned())
    );
    assert_eq!(
        host.reads.get(),
        2,
        "asks for the length, then for the data"
    );
    let none = Scripted::new(0, None);
    assert_eq!(none.event::<SystemStarted>(), Err(ReadError::OutOfPhase));
    let mut handlers = Handlers::NONE;
    handlers.system_started = Some(|started: &SystemStarted, host: &Scripted| {
        let _ = host.info(&started.commit);
    });
    let room = Scripted::new(0, Some(br#"{"commit":"abc"}"#));
    assert_eq!(
        dispatch(&room, SystemStarted::NUMBER, 16, &handlers),
        Ok(())
    );
    assert_eq!(room.reads.get(), 1, "one read when there is room for all");
    assert_eq!(
        ReadError::OutOfPhase.to_string(),
        "there is no event to read here"
    );
    let other = Scripted::new(0, Some(br#"{"commit":"abc"}"#));
    assert_eq!(
        other.event::<RequestReceived>(),
        Err(ReadError::Malformed {
            reason: "method is missing".to_owned()
        })
    );
}

#[test]
fn a_recorder_records_lines_and_gives_its_event() {
    let host = Recorder::new();
    assert_eq!(host.warning("one"), Ok(()));
    assert_eq!(host.error("two"), Ok(()));
    assert_eq!(
        host.lines(),
        [
            (Level::Warning, "one".to_owned()),
            (Level::Error, "two".to_owned())
        ]
    );
    assert_eq!(host.event::<SystemStarted>(), Err(ReadError::OutOfPhase));

    let denying = Recorder::new().denying_log();
    assert_eq!(denying.info("x"), Err(LogError::Denied));
    assert_eq!(denying.lines(), []);

    let limited = Recorder::new().over_limit_after(2);
    let results: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|text| limited.info(text))
        .collect();
    assert_eq!(results, [Ok(()), Ok(()), Err(LogError::OverLimit)]);
    assert_eq!(limited.lines().len(), 2);

    let request = RequestReceived::example("/x");
    let given = Recorder::new().with_event(&request);
    assert_eq!(given.event::<RequestReceived>(), Ok(request.clone()));
    let mut small = [0_u8; 4];
    assert_eq!(
        usize::try_from(given.read(&mut small)).ok(),
        Some(request.to_json().len())
    );
    assert_eq!(small, [0; 4], "nothing is copied without room for all");
}
