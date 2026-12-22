//! The custom section `whispercms-sdk`, from which `whisper extension build` learns what a module
//! handles (specs/024-extension-sdk data-model.md, *The custom section*).

use crate::HOST_INTERFACE;
use crate::plugin_event::{Declared, of_another};

/// The name of each event as `plugin!` takes it and as a manifest has it, in the order of their
/// numbers.
const EVENTS: [(&str, &str); 6] = [
    ("request_received", "request.received"),
    ("content_resolved", "content.resolved"),
    ("response_answering", "response.answering"),
    ("response_sent", "response.sent"),
    ("system_started", "system.started"),
    ("system_stopping", "system.stopping"),
];

/// How the first line begins.
pub(crate) const HOST_KEY: &str = "host-interface=";

/// The length of the section of a plugin whose table names `handled`, `start` among them or not, and
/// which emits and listens to `events`.
///
/// ```
/// use whispercms::__private::section_len;
///
/// assert_eq!(section_len(&["start"], &[]), "host-interface=^0.3\n".len());
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section_len(handled: &[&str], events: &[Declared]) -> usize {
    let mut length = HOST_KEY.len() + HOST_INTERFACE.len() + 1 + declared_len(events);
    let mut events: &[(&str, &str)] = &EVENTS;
    while let [(name, event), rest @ ..] = events {
        if names(handled, name) {
            length += event.len() + 1;
        }
        events = rest;
    }
    length
}

/// The section of a plugin whose table names `handled`: `host-interface=<range>`, then each
/// handled event's manifest name, in the order of their numbers, each on a line of its own, and then
/// what the manifest says of each of `events`: `emits <name>` or `listens <name>`, `about <text>` for each
/// line of its comment, and `value <name> <type>` for each value. `N` is [`section_len`] of both; a
/// shorter section is cut.
///
/// ```
/// use whispercms::__private::section;
///
/// let handled = ["system_stopping", "start", "request_received"];
/// assert_eq!(
///     &section::<53>(&handled, &[]),
///     b"host-interface=^0.3\nrequest.received\nsystem.stopping\n"
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section<const N: usize>(handled: &[&str], declared: &[Declared]) -> [u8; N] {
    let mut section = [0; N];
    let mut rest: &mut [u8] = &mut section;
    rest = put(rest, HOST_KEY);
    rest = put(rest, HOST_INTERFACE);
    rest = put(rest, "\n");
    let mut events: &[(&str, &str)] = &EVENTS;
    while let [(name, event), more @ ..] = events {
        if names(handled, name) {
            rest = put(rest, event);
            rest = put(rest, "\n");
        }
        events = more;
    }
    let _ = declare(rest, declared);
    section
}

/// How the line of an event begins that the plugin emits, and of one that it listens to.
const fn begins(event: &Declared) -> &'static str {
    if of_another(event) {
        "listens "
    } else {
        "emits "
    }
}

/// The length of what [`declare`] writes for `events`.
const fn declared_len(mut events: &[Declared]) -> usize {
    let mut length = 0;
    while let [event, more @ ..] = events {
        length += begins(event).len() + event.name.len() + 1;
        let mut about = event.about;
        while let [line, rest @ ..] = about {
            if let Some(line) = line {
                length += ABOUT.len() + line.len() + 1;
            }
            about = rest;
        }
        let mut values = event.values;
        while let [(name, [kind, list, optional]), rest @ ..] = values {
            length += VALUE.len() + name.len() + 1 + kind.len() + list.len() + optional.len() + 1;
            values = rest;
        }
        events = more;
    }
    length
}

/// How a line of an event's comment begins.
const ABOUT: &str = "about ";
/// How the line of an event's value begins.
const VALUE: &str = "value ";

/// Writes what the manifest says of `events` at the beginning of `section`, and gives the rest.
const fn declare<'a>(mut section: &'a mut [u8], mut events: &[Declared]) -> &'a mut [u8] {
    while let [event, more @ ..] = events {
        section = put(section, begins(event));
        section = put(section, event.name);
        section = put(section, "\n");
        let mut about = event.about;
        while let [line, rest @ ..] = about {
            if let Some(line) = line {
                section = put(section, ABOUT);
                section = put_line(section, line);
                section = put(section, "\n");
            }
            about = rest;
        }
        let mut values = event.values;
        while let [(name, [kind, list, optional]), rest @ ..] = values {
            section = put(section, VALUE);
            section = put(section, name);
            section = put(section, " ");
            section = put(section, kind);
            section = put(section, list);
            section = put(section, optional);
            section = put(section, "\n");
            values = rest;
        }
        events = more;
    }
    section
}

/// Writes `text` as [`put`] does, with a space for each end of a line.
const fn put_line<'a>(mut section: &'a mut [u8], text: &str) -> &'a mut [u8] {
    let mut text = text.as_bytes();
    loop {
        match (section, text) {
            ([slot, rest @ ..], [byte, more @ ..]) => {
                *slot = if *byte == b'\n' { b' ' } else { *byte };
                section = rest;
                text = more;
            }
            (rest, _) => return rest,
        }
    }
}

/// Whether `handled` has `name`.
const fn names(mut handled: &[&str], name: &str) -> bool {
    while let [given, rest @ ..] = handled {
        if same(given.as_bytes(), name.as_bytes()) {
            return true;
        }
        handled = rest;
    }
    false
}

/// Writes `text` at the beginning of `section`, as far as it has room, and gives the rest.
pub(crate) const fn put<'a>(mut section: &'a mut [u8], text: &str) -> &'a mut [u8] {
    let mut text = text.as_bytes();
    loop {
        match (section, text) {
            ([slot, rest @ ..], [byte, more @ ..]) => {
                *slot = *byte;
                section = rest;
                text = more;
            }
            (rest, _) => return rest,
        }
    }
}

/// Whether `a` and `b` are the same bytes.
pub(crate) const fn same(mut a: &[u8], mut b: &[u8]) -> bool {
    loop {
        match (a, b) {
            ([], []) => return true,
            ([x, more_a @ ..], [y, more_b @ ..]) if *x == *y => {
                a = more_a;
                b = more_b;
            }
            _ => return false,
        }
    }
}
