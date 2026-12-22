//! The custom section `whispercms-sdk`, from which `whisper extension build` learns what a module
//! handles (specs/024-extension-sdk data-model.md, *The custom section*).

use crate::HOST_INTERFACE;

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

/// The length of the section of a plugin whose table names `handled`, `start` among them or not.
///
/// ```
/// use whispercms::__private::section_len;
///
/// assert_eq!(section_len(&["start"]), "host-interface=^0.3\n".len());
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section_len(handled: &[&str]) -> usize {
    let mut length = HOST_KEY.len() + HOST_INTERFACE.len() + 1;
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
/// handled event's manifest name, in the order of their numbers, each on a line of its own. `N` is
/// [`section_len`] of `handled`; a shorter section is cut.
///
/// ```
/// use whispercms::__private::section;
///
/// let handled = ["system_stopping", "start", "request_received"];
/// assert_eq!(
///     &section::<53>(&handled),
///     b"host-interface=^0.3\nrequest.received\nsystem.stopping\n"
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section<const N: usize>(handled: &[&str]) -> [u8; N] {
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
    let _ = rest;
    section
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
