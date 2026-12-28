//! `plugin!`: the table of handlers type-checks, and its handlers run with `Recorder`; the custom
//! section says what it handles (specs/024-extension-sdk research R4, data-model.md).

use whispercms::__private::{section, section_len};
use whispercms::{
    ContentChanged, ContentResolved, Event, Host, Level, Recorder, RequestReceived,
    ResponseAnswering, ResponseSent, SystemStarted, SystemStopping,
};

fn on_start(host: &impl Host) {
    let _ = host.info("start");
}

fn on_request(request: &RequestReceived, host: &impl Host) {
    let _ = host.info(&request.path);
}

fn on_content(content: &ContentResolved, host: &impl Host) {
    let _ = host.info(&content.kind);
}

fn on_answering(answer: &ResponseAnswering, host: &impl Host) {
    let _ = host.info(&answer.status.to_string());
}

fn on_sent(sent: &ResponseSent, host: &impl Host) {
    let _ = host.info(&sent.status.to_string());
}

fn on_started(started: &SystemStarted, host: &impl Host) {
    let _ = host.info(&started.commit);
}

fn on_stopping(stopping: &SystemStopping, host: &impl Host) {
    let _ = host.info(&stopping.commit);
}

fn on_changed(changed: &ContentChanged, host: &impl Host) {
    let _ = host.info(&changed.parts.to_string());
}

whispercms::plugin! {
    start: on_start,
    request_received: on_request,
    content_resolved: on_content,
    response_answering: on_answering,
    response_sent: on_sent,
    system_started: on_started,
    system_stopping: on_stopping,
    content_changed: on_changed,
}

#[test]
fn every_handler_of_the_table_runs_with_a_recorder() {
    let handlers = __whispercms_handlers::<Recorder>();
    let host = Recorder::new();
    if let Some(start) = handlers.start {
        start(&host);
    }
    let request = RequestReceived::example("/r");
    let mut ran = 0;
    if let Some(handler) = handlers.request_received {
        handler(&request, &host);
        ran += 1;
    }
    let event = SystemStarted {
        commit: SystemStarted::NAME.to_owned(),
        cut: Vec::new(),
    };
    let started = Recorder::new().with_event(&event);
    let length = i32::try_from(event.to_json().len()).unwrap_or(0);
    let number = SystemStarted::NUMBER;
    assert_eq!(
        whispercms::__private::dispatch(&started, number, length, &handlers),
        Ok(())
    );
    assert_eq!(
        started.lines(),
        [(Level::Info, "system.started".to_owned())]
    );
    assert_eq!(ran, 1);
    assert_eq!(
        host.lines(),
        [
            (Level::Info, "start".to_owned()),
            (Level::Info, "/r".to_owned())
        ]
    );
    let all = [
        handlers.content_resolved.is_some(),
        handlers.response_answering.is_some(),
        handlers.response_sent.is_some(),
        handlers.system_stopping.is_some(),
        handlers.content_changed.is_some(),
    ];
    assert_eq!(all, [true; 5]);
}

mod only_start {
    use whispercms::{Host, Recorder};

    fn on_start(host: &impl Host) {
        let _ = host.debug("only");
    }

    whispercms::plugin! { start: on_start }

    #[test]
    fn a_plugin_may_have_only_start() {
        let handlers = __whispercms_handlers::<Recorder>();
        assert!(handlers.start.is_some() && handlers.request_received.is_none());
    }
}

mod nothing {
    whispercms::plugin! {}

    #[test]
    fn a_plugin_may_handle_nothing() {
        let handlers = __whispercms_handlers::<whispercms::Recorder>();
        assert!(handlers.start.is_none() && handlers.system_started.is_none());
    }
}

#[test]
fn the_section_names_the_host_interface_and_the_handled_events_in_order() {
    const HANDLED: &[&str] = &[
        "system_stopping",
        "start",
        "content_resolved",
        "request_received",
    ];
    const LENGTH: usize = section_len(HANDLED, &[], &[], &[], &[]);
    const NONE: &[&str] = &[];
    const ALL: &[&str] = &[
        "request_received",
        "content_resolved",
        "response_answering",
        "response_sent",
        "system_started",
        "system_stopping",
        "content_changed",
    ];
    let written = section::<LENGTH>(HANDLED, &[], &[], &[], &[]);
    assert_eq!(
        section_len(std::hint::black_box(HANDLED), &[], &[], &[], &[]),
        LENGTH
    );
    assert_eq!(
        section::<LENGTH>(std::hint::black_box(HANDLED), &[], &[], &[], &[]),
        written
    );
    assert_eq!(
        String::from_utf8_lossy(&written),
        "host-interface=^0.3\nrequest.received\ncontent.resolved\nsystem.stopping\n"
    );
    assert_eq!(
        &section::<{ section_len(NONE, &[], &[], &[], &[]) }>(NONE, &[], &[], &[], &[]),
        b"host-interface=^0.3\n"
    );
    assert_eq!(
        &section::<4>(HANDLED, &[], &[], &[], &[]),
        b"host",
        "a shorter section is cut"
    );
    assert_eq!(
        String::from_utf8_lossy(&section::<{ section_len(ALL, &[], &[], &[], &[]) }>(
            ALL,
            &[],
            &[],
            &[],
            &[]
        )),
        "host-interface=^0.3\nrequest.received\ncontent.resolved\nresponse.answering\n\
         response.sent\nsystem.started\nsystem.stopping\ncontent.changed\n"
    );
    let unknown = ["request_receive", "request_receivedx"];
    assert_eq!(
        section_len(&unknown, &[], &[], &[], &[]),
        section_len(NONE, &[], &[], &[], &[])
    );
}
