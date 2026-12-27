//! The custom section `whispercms-sdk` of a theme, from which `whisper extension build` learns its
//! routes (specs/025-theme-runtime research R15).

use super::HOST_INTERFACE;
use crate::section::{
    HOST_KEY, SETTING, declare_settings, events_len, put, put_events, same, settings_len,
};
use crate::setting::DeclaredSetting;

/// The line that tells a theme's section from a plugin's.
const KIND: &str = "kind=theme\n";

/// How a route begins: with its method.
const METHOD: &str = "GET ";

/// The length of the section of a theme with the handlers `events` of the sitemap, and with `routes`: the name of each entry of `theme!`, and what it
/// is of, or nothing; and with `settings`.
///
/// ```
/// use whispercms::theme::section_len;
///
/// assert_eq!(
///     section_len(&[], &[("fallback", "")], &[]),
///     "host-interface=^0.3.1\nkind=theme\nGET fallback\n".len()
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section_len(
    events: &[&str],
    mut routes: &[(&str, &str)],
    settings: &[DeclaredSetting],
) -> usize {
    let mut length = HOST_KEY.len() + HOST_INTERFACE.len() + 1 + KIND.len();
    length += events_len(events) + settings_len(settings);
    while let [(name, of), rest @ ..] = routes {
        length += METHOD.len() + of.len() + 1;
        if !is_address(name) {
            length += name.len();
            if !of.is_empty() {
                length += 1;
            }
        }
        routes = rest;
    }
    length
}

/// The section of a theme with `events` and `routes`: `host-interface=<range>`, `kind=theme`, and each event and
/// each route as a manifest has it, in their order, each on a line of its own, and then `settings` as a
/// plugin has them. `N` is [`section_len`] of all; a shorter section is cut.
///
/// ```
/// use whispercms::theme::{section, section_len};
///
/// const ROUTES: &[(&str, &str)] =
///     &[("not_found", ""), ("archive", "tags"), ("address", "/projects/{name}/")];
/// const EVENTS: &[&str] = &["sitemap"];
/// let section = section::<{ section_len(EVENTS, ROUTES, &[]) }>(EVENTS, ROUTES, &[]);
/// let lines = "host-interface=^0.3.1\nkind=theme\nsitemap.entries\nGET not-found\nGET archive:tags\nGET /projects/{name}/\n";
/// assert_eq!(section, lines.as_bytes());
/// ```
#[doc(hidden)]
#[must_use]
pub const fn section<const N: usize>(
    events: &[&str],
    mut routes: &[(&str, &str)],
    settings: &[DeclaredSetting],
) -> [u8; N] {
    let mut section = [0; N];
    let mut rest: &mut [u8] = &mut section;
    rest = put(rest, HOST_KEY);
    rest = put(rest, HOST_INTERFACE);
    rest = put(rest, "\n");
    rest = put(rest, KIND);
    rest = put_events(rest, events);
    while let [(name, of), more @ ..] = routes {
        rest = put(rest, METHOD);
        if !is_address(name) {
            rest = put_name(rest, name);
            if !of.is_empty() {
                rest = put(rest, ":");
            }
        }
        rest = put(rest, of);
        rest = put(rest, "\n");
        routes = more;
    }
    let _ = declare_settings(rest, SETTING, settings);
    section
}

/// Whether the entry `name` is an address of the theme's own, which is its route as it is.
const fn is_address(name: &str) -> bool {
    same(name.as_bytes(), b"address")
}

/// Writes the `name` of an entry as a manifest has it, with `-` for `_`.
const fn put_name<'a>(mut section: &'a mut [u8], name: &str) -> &'a mut [u8] {
    let mut name = name.as_bytes();
    loop {
        match (section, name) {
            ([slot, rest @ ..], [byte, more @ ..]) => {
                *slot = if *byte == b'_' { b'-' } else { *byte };
                section = rest;
                name = more;
            }
            (rest, _) => return rest,
        }
    }
}
