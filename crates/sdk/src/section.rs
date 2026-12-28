//! The custom section `whispercms-sdk`, from which `whisper extension build` learns what a module
//! handles (specs/024-extension-sdk data-model.md, *The custom section*).

use crate::HOST_INTERFACE;
use crate::endpoint::DeclaredEndpoint;
use crate::plugin_event::{Declared, of_another};
use crate::service::DeclaredService;
use crate::setting::DeclaredSetting;

/// The name of each event as `plugin!` takes it and as a manifest has it, in the order of their
/// numbers.
const EVENTS: [(&str, &str); 9] = [
    ("request_received", "request.received"),
    ("content_resolved", "content.resolved"),
    ("response_answering", "response.answering"),
    ("response_sent", "response.sent"),
    ("system_started", "system.started"),
    ("system_stopping", "system.stopping"),
    ("sitemap", "sitemap.entries"),
    ("sitemap_additions", "sitemap.additions"),
    ("content_changed", "content.changed"),
];

/// How the first line begins.
pub(crate) const HOST_KEY: &str = "host-interface=";

/// The length of the section of a plugin whose table names `handled`, `start` among them or not, and
/// which emits and listens to `events`, answers at `endpoints`, and calls `services`.
///
/// ```
/// use whispercms::__private::section_len;
///
/// assert_eq!(section_len(&["start"], &[], &[], &[], &[]), "host-interface=^0.3\n".len());
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section_len(
    handled: &[&str],
    events: &[Declared],
    endpoints: &[DeclaredEndpoint],
    services: &[DeclaredService],
    settings: &[DeclaredSetting],
) -> usize {
    let mut length = HOST_KEY.len() + HOST_INTERFACE.len() + 1;
    length += declared_len(events) + endpoints_len(endpoints) + services_len(services);
    length += settings_len(settings);
    length + events_len(handled)
}

/// The length of the lines for the `handled` events.
pub(crate) const fn events_len(handled: &[&str]) -> usize {
    let mut length = 0;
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
/// line of its comment, and `value <name> <type>` for each value. Then it says so of each of `endpoints`:
/// `endpoint <name>`, `about`, `method <method>`, `path <path>`, `header <name>` for each,
/// `largest-message <bytes>`, `signature <form>` or `token <header>`, and `secret <name>`; and of each
/// of `services`: `service <host>`, `about`, `bearer <secret>`, or `header <name>` or `user <name>` with
/// `secret <name>`, and `wait true`. Last it says of each of `settings` `setting <name>`, `about`, and `is`
/// with its type and options as an object of JSON, and then `field <name>` with the same for each field of
/// a group. `N` is [`section_len`] of all; a shorter section is cut.
///
/// ```
/// use whispercms::__private::section;
///
/// let handled = ["system_stopping", "start", "request_received"];
/// assert_eq!(
///     &section::<53>(&handled, &[], &[], &[], &[]),
///     b"host-interface=^0.3\nrequest.received\nsystem.stopping\n"
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section<const N: usize>(
    handled: &[&str],
    declared: &[Declared],
    endpoints: &[DeclaredEndpoint],
    services: &[DeclaredService],
    settings: &[DeclaredSetting],
) -> [u8; N] {
    let mut section = [0; N];
    let mut rest: &mut [u8] = &mut section;
    rest = put(rest, HOST_KEY);
    rest = put(rest, HOST_INTERFACE);
    rest = put(rest, "\n");
    let rest = put_events(rest, handled);
    let rest = declare(rest, declared);
    let rest = declare_endpoints(rest, endpoints);
    let rest = declare_services(rest, services);
    let _ = declare_settings(rest, SETTING, settings);
    section
}

/// Writes a line for each of the `handled` events.
pub(crate) const fn put_events<'a>(mut rest: &'a mut [u8], handled: &[&str]) -> &'a mut [u8] {
    let mut events: &[(&str, &str)] = &EVENTS;
    while let [(name, event), more @ ..] = events {
        if names(handled, name) {
            rest = put(rest, event);
            rest = put(rest, "\n");
        }
        events = more;
    }
    rest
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
        length += about_len(event.about);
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
        section = put_about(section, event.about);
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

/// The length of what [`put_about`] writes for the comment `about`.
const fn about_len(mut about: &[Option<&str>]) -> usize {
    let mut length = 0;
    while let [line, rest @ ..] = about {
        if let Some(line) = line {
            length += ABOUT.len() + line.len() + 1;
        }
        about = rest;
    }
    length
}

/// Writes each line of the comment `about` at the beginning of `section`, and gives the rest.
const fn put_about<'a>(mut section: &'a mut [u8], mut about: &[Option<&str>]) -> &'a mut [u8] {
    while let [line, rest @ ..] = about {
        if let Some(line) = line {
            section = put(section, ABOUT);
            section = put_line(section, line, b' ');
            section = put(section, "\n");
        }
        about = rest;
    }
    section
}

/// How the lines of an endpoint begin.
const ENDPOINT: &str = "endpoint ";
const METHOD: &str = "method ";
const PATH: &str = "path ";
const HEADER: &str = "header ";
const LARGEST: &str = "largest-message ";
const SIGNATURE: &str = "signature ";
const TOKEN: &str = "token ";
const SECRET: &str = "secret ";

/// How a proof is written: how its first line begins, what is in it, and the name of the secret.
const fn proof(endpoint: &DeclaredEndpoint) -> Option<(&'static str, &'static str, &'static str)> {
    match (endpoint.signature, endpoint.token) {
        (Some(signature), _) => {
            let (form, secret) = signature.parts();
            Some((SIGNATURE, form, secret))
        }
        (None, Some((header, secret))) => Some((TOKEN, header, secret)),
        (None, None) => None,
    }
}

/// The length of what [`declare_endpoints`] writes for `endpoints`.
const fn endpoints_len(mut endpoints: &[DeclaredEndpoint]) -> usize {
    let mut length = 0;
    while let [endpoint, more @ ..] = endpoints {
        length += ENDPOINT.len() + endpoint.name.len() + 1;
        length += about_len(endpoint.about);
        length += METHOD.len() + endpoint.method.len() + 1;
        length += PATH.len() + endpoint.path.len() + 1;
        let mut headers = endpoint.headers;
        while let [header, rest @ ..] = headers {
            length += HEADER.len() + header.len() + 1;
            headers = rest;
        }
        if let Some(bytes) = endpoint.largest_message {
            length += LARGEST.len() + digits(bytes) + 1;
        }
        if let Some((begins, by, secret)) = proof(endpoint) {
            length += begins.len() + by.len() + 1 + SECRET.len() + secret.len() + 1;
        }
        endpoints = more;
    }
    length
}

/// Writes what the manifest says of `endpoints` at the beginning of `section`, and gives the rest.
const fn declare_endpoints<'a>(
    mut section: &'a mut [u8],
    mut endpoints: &[DeclaredEndpoint],
) -> &'a mut [u8] {
    while let [endpoint, more @ ..] = endpoints {
        section = put_all(section, ENDPOINT, endpoint.name);
        section = put_about(section, endpoint.about);
        section = put_all(section, METHOD, endpoint.method);
        section = put_all(section, PATH, endpoint.path);
        let mut headers = endpoint.headers;
        while let [header, rest @ ..] = headers {
            section = put_all(section, HEADER, header);
            headers = rest;
        }
        if let Some(bytes) = endpoint.largest_message {
            section = put(section, LARGEST);
            section = put_number(section, bytes);
            section = put(section, "\n");
        }
        if let Some((begins, by, secret)) = proof(endpoint) {
            section = put_all(section, begins, by);
            section = put_all(section, SECRET, secret);
        }
        endpoints = more;
    }
    section
}

/// How the lines of a service begin.
const SERVICE: &str = "service ";
const BEARER: &str = "bearer ";
const USER: &str = "user ";
/// The line of one that is waited for.
const WAIT: &str = "wait true\n";

/// How the key of a service is written: how its first line begins, and what is in it, and the name of
/// the secret, if it is on a line of its own.
const fn key(
    service: &DeclaredService,
) -> Option<(&'static str, &'static str, Option<&'static str>)> {
    match (service.bearer, service.header, service.user) {
        (Some(secret), _, _) => Some((BEARER, secret, None)),
        (_, Some((header, secret)), _) => Some((HEADER, header, Some(secret))),
        (_, _, Some((user, secret))) => Some((USER, user, Some(secret))),
        (None, None, None) => None,
    }
}

/// The length of what [`declare_services`] writes for `services`.
const fn services_len(mut services: &[DeclaredService]) -> usize {
    let mut length = 0;
    while let [service, more @ ..] = services {
        length += SERVICE.len() + service.host.len() + 1;
        length += about_len(service.about);
        if let Some((begins, by, secret)) = key(service) {
            length += begins.len() + by.len() + 1;
            if let Some(secret) = secret {
                length += SECRET.len() + secret.len() + 1;
            }
        }
        if service.wait {
            length += WAIT.len();
        }
        services = more;
    }
    length
}

/// Writes what the manifest says of `services` at the beginning of `section`, and gives the rest.
const fn declare_services<'a>(
    mut section: &'a mut [u8],
    mut services: &[DeclaredService],
) -> &'a mut [u8] {
    while let [service, more @ ..] = services {
        section = put_all(section, SERVICE, service.host);
        section = put_about(section, service.about);
        if let Some((begins, by, secret)) = key(service) {
            section = put_all(section, begins, by);
            if let Some(secret) = secret {
                section = put_all(section, SECRET, secret);
            }
        }
        if service.wait {
            section = put(section, WAIT);
        }
        services = more;
    }
    section
}

/// How the line of a setting begins, that of a field of a group, and that of what either is.
pub(crate) const SETTING: &str = "setting ";
const FIELD: &str = "field ";
const IS: &str = "is ";

/// The length of what [`declare_settings`] writes for `settings`.
pub(crate) const fn settings_len(settings: &[DeclaredSetting]) -> usize {
    declarations_len(SETTING, settings)
}

/// The same for lines that `begins` begins.
const fn declarations_len(begins: &str, mut settings: &[DeclaredSetting]) -> usize {
    let mut length = 0;
    while let [setting, more @ ..] = settings {
        length += begins.len() + setting.name.len() + 1;
        length += about_len(setting.about);
        length += IS.len() + "{\"type\":\"\"}\n".len() + setting.of.len();
        let mut options = setting.options;
        while let [(option, value), rest @ ..] = options {
            length += ",\"\":".len() + option.len() + value.len();
            options = rest;
        }
        length += declarations_len(FIELD, setting.fields);
        settings = more;
    }
    length
}

/// Writes what the manifest says of `settings` at the beginning of `section`, and gives the rest.
pub(crate) const fn declare_settings<'a>(
    mut section: &'a mut [u8],
    begins: &str,
    mut settings: &[DeclaredSetting],
) -> &'a mut [u8] {
    while let [setting, more @ ..] = settings {
        section = put(section, begins);
        section = put_line(section, setting.name, b' ');
        section = put(section, "\n");
        section = put_about(section, setting.about);
        section = put(section, IS);
        section = put(section, "{\"type\":\"");
        section = put(section, setting.of);
        section = put(section, "\"");
        let mut options = setting.options;
        while let [(option, value), rest @ ..] = options {
            section = put(section, ",\"");
            section = put(section, option);
            section = put(section, "\":");
            // A tab is as good as the end of a line between values, and refused inside a text.
            section = put_line(section, value, b'\t');
            options = rest;
        }
        section = put(section, "}\n");
        section = declare_settings(section, FIELD, setting.fields);
        settings = more;
    }
    section
}

/// Writes a line that `begins` so and goes on with `text`, and gives the rest.
const fn put_all<'a>(section: &'a mut [u8], begins: &str, text: &str) -> &'a mut [u8] {
    let section = put(section, begins);
    let section = put(section, text);
    put(section, "\n")
}

/// How many digits `number` has.
const fn digits(mut number: usize) -> usize {
    let mut count = 1;
    while number > 9 {
        number /= 10;
        count += 1;
    }
    count
}

/// Writes the digits of `number`, and gives the rest.
const fn put_number(mut section: &mut [u8], number: usize) -> &mut [u8] {
    let mut left = digits(number);
    while left > 0 {
        left -= 1;
        let mut digit = number;
        let mut shift = left;
        while shift > 0 {
            digit /= 10;
            shift -= 1;
        }
        section = put(section, digit_text(digit % 10));
    }
    section
}

/// The digit `digit` as text.
const fn digit_text(digit: usize) -> &'static str {
    match digit {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        _ => "9",
    }
}

/// Writes `text` as [`put`] does, with `instead` for each end of a line.
const fn put_line<'a>(mut section: &'a mut [u8], text: &str, instead: u8) -> &'a mut [u8] {
    let mut text = text.as_bytes();
    loop {
        match (section, text) {
            ([slot, rest @ ..], [byte, more @ ..]) => {
                *slot = if *byte == b'\n' { instead } else { *byte };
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
