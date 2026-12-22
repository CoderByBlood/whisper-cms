//! The order in which plugins are told of each other's events (specs/081-plugin-events US2, SC-004).

use domain::extension::EventName;
use testkit::packages::modules;

use crate::events::{Record, generated, heard};
use crate::tellers::{OF_A_PLUGIN, plugin};

/// The events at which the shop emits, but for the start, which is told by who starts a server.
const EVENTS: [EventName; 5] = [
    EventName::RequestReceived,
    EventName::ContentResolved,
    EventName::ResponseAnswering,
    EventName::ResponseSent,
    EventName::SystemStopping,
];

/// What the two subscribers write when the shop emits at `event`: `acme/a` uses one value, and
/// `acme/z` both. The shop emits twice.
fn round(event: EventName) -> Record {
    let label = format!("{event} Warning");
    let line = |id: &str, turn: u8| {
        let turn = if id == "acme/z" {
            format!(r#","turn":{turn}"#)
        } else {
            String::new()
        };
        let text = format!(r#"{{"event":"acme/shop:x","data":{{"at":"{event}"{turn}}}}}"#);
        (label.clone(), text)
    };
    let turns = [1, 2].map(|turn| [line("acme/a", turn), line("acme/z", turn)]);
    turns.concat()
}

#[test]
fn a_thousand_requests_tell_the_same_plugins_the_same_in_the_same_order() {
    let emitted = EVENTS.map(|event| {
        [1, 2].map(|turn| {
            let data = format!(r#"{{"event":"x","data":{{"turn":{turn},"at":"{event}"}}}}"#);
            (event.number(), data)
        })
    });
    let emitted = emitted.concat();
    let actions: Vec<_> = emitted
        .iter()
        .map(|(event, data)| (*event, "emit", data.as_str()))
        .collect();
    let shop = plugin(
        "acme/shop",
        &EVENTS.map(EventName::as_str),
        "[emits.x]\nvalues = { at = \"text\", turn = \"integer\" }\n",
        &modules::acting(&actions, ""),
    );
    // Those who listen also try to emit, which nobody may who is told of an event of a plugin.
    let again = r#"{"event":"y","data":{}}"#;
    let actions = [(OF_A_PLUGIN, "emit", again), (OF_A_PLUGIN, "echo", "")];
    let listener = |id, values: &str| {
        let tables = format!("[emits.y]\n[listens.\"acme/shop:x\"]\nvalues = {values}\n");
        (id, plugin(id, &[], &tables, &modules::acting(&actions, "")))
    };
    let plugins = [
        listener("acme/a", r#"{ at = "text" }"#),
        ("acme/shop", shop),
        listener("acme/z", r#"{ at = "text", turn = "integer" }"#),
    ];
    let requests = 1_000;
    let mut before = Record::new();
    let mut sent = Record::new();
    for number in 0..requests {
        let (target, _) = generated(number);
        before.extend(round(EventName::RequestReceived));
        if target.starts_with("/about/") {
            before.extend(round(EventName::ContentResolved));
        }
        before.extend(round(EventName::ResponseAnswering));
        sent.extend(round(EventName::ResponseSent));
    }
    before.extend(round(EventName::SystemStopping));
    sent.sort();
    let first = heard(&plugins, requests);
    assert_eq!(first, (before, sent));
    assert_eq!(heard(&plugins, requests), first);
}
