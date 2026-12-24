//! Modules of plugins that call services (specs/028-outbound-network contracts/host-interface.md).

use super::modules::text;

/// A call that a module makes: its head and its message.
pub type Made<'a> = (&'a str, &'a [u8]);

/// What the module of a plugin with services does.
#[derive(Clone, Copy, Debug, Default)]
pub struct Calling<'a> {
    /// The calls that it hands over at events, each with the event's number.
    pub at_events: &'a [(i32, &'a [Made<'a>])],
    /// Those that its endpoints hand over. They answer 200 with a character for each: `0` for a call that
    /// was taken, or else the digit of the result, such as `4` for -4. `None` for a plugin without
    /// endpoints.
    pub at_endpoints: Option<&'a [Made<'a>]>,
    /// Those that it waits for in every handler of an event or an endpoint, after it handed over the
    /// others. Its endpoints answer also a character for each of these, and then the outcome that they
    /// find in the end, and the content of its answer.
    pub waits: &'a [Made<'a>],
    /// Those that it hands over when it is told what came of one.
    pub at_outcomes: &'a [Made<'a>],
    /// What else it does then, in WebAssembly's text form.
    pub end: &'a str,
}

/// Where a module keeps the results of its calls, and what it reads.
const RESULTS: usize = 0;
const READ: usize = 1 << 16;

/// The module of `calling`. When it is told what came of a call, it writes that to the log as a warning,
/// which a server shows without being asked, and the content of the answer after it, if that is text.
#[must_use]
pub fn calling(calling: &Calling<'_>) -> Vec<u8> {
    // The texts come after what is read, which has at most 1 MiB.
    let start = READ + (17 << 16);
    let mut data = Vec::new();
    let mut put = |bytes: &[u8]| {
        let place = format!(
            "(i32.const {}) (i32.const {})",
            start + data.len(),
            bytes.len()
        );
        data.extend_from_slice(bytes);
        place
    };
    let head = put(br#"{"status":200,"type":"text/plain"}"#);
    let mut make = |function: &str, first: usize, calls: &[Made<'_>]| {
        let calls = calls.iter().enumerate().map(|(at, (head, message))| {
            let (head, message) = (put(head.as_bytes()), put(message));
            let at = RESULTS + first + at;
            format!(
                "(i32.store8 (i32.const {at})
                    (i32.sub (i32.const 48) (call {function} {head} {message})))"
            )
        });
        calls.collect::<Vec<_>>().concat()
    };
    let events = calling.at_events.iter().map(|(event, calls)| {
        let calls = make("$call", 0, calls) + &make("$wait", calls.len(), calling.waits);
        format!("(if (i32.eq (local.get $event) (i32.const {event})) (then {calls}))")
    });
    let events: Vec<_> = events.collect();
    let events = if events.is_empty() {
        String::new()
    } else {
        format!(
            r#"(func (export "whispercms_event") (param $event i32) (param i32) {})"#,
            events.concat()
        )
    };
    let outcomes = make("$call", 0, calling.at_outcomes);
    let endpoints = calling.at_endpoints.map(|calls| {
        let results = make("$call", 0, calls) + &make("$wait", calls.len(), calling.waits);
        let end = RESULTS + calls.len() + calling.waits.len();
        let found = if calling.waits.is_empty() {
            String::new()
        } else {
            "(local.set $end (i32.add (local.get $end)
                (call $outcome (local.get $end) (i32.const 65536))))
             (local.set $end (i32.add (local.get $end)
                (call $content (local.get $end) (i32.const 1048576))))"
                .to_owned()
        };
        format!(
            r#"(func (export "whispercms_endpoint") (param i32 i32) (local $end i32) {results}
                (local.set $end (i32.const {end})) {found}
                (drop (call $answer {head} (i32.const {RESULTS}) (local.get $end))))"#
        )
    });
    let wait = (!calling.waits.is_empty()).then_some(
        r#"(import "whispercms:services-wait" "wait"
            (func $wait (param i32 i32 i32 i32) (result i32)))"#,
    );
    let answer = endpoints.as_ref().map(|_| {
        r#"(import "whispercms:endpoint" "answer"
            (func $answer (param i32 i32 i32 i32) (result i32)))"#
    });
    let escaped: Vec<_> = data.iter().map(|byte| format!("\\{byte:02x}")).collect();
    text(&format!(
        r#"(module
            (import "whispercms:services" "call"
                (func $call (param i32 i32 i32 i32) (result i32)))
            (import "whispercms:services" "outcome" (func $outcome (param i32 i32) (result i32)))
            (import "whispercms:services" "content" (func $content (param i32 i32) (result i32)))
            (import "whispercms:log" "write" (func $write (param i32 i32 i32) (result i32)))
            {} {}
            (memory (export "memory") {})
            (data (i32.const {start}) "{}")
            {events} {}
            (func (export "whispercms_outcome") (param i32 i32)
                (drop (call $write (i32.const 2) (i32.const {READ})
                    (call $outcome (i32.const {READ}) (i32.const 1114112))))
                (drop (call $write (i32.const 2) (i32.const {READ})
                    (call $content (i32.const {READ}) (i32.const 1114112))))
                {outcomes} {}))"#,
        answer.unwrap_or_default(),
        wait.unwrap_or_default(),
        (start + data.len()) / READ + 1,
        escaped.concat(),
        endpoints.unwrap_or_default(),
        calling.end,
    ))
}
