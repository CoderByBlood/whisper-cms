//! The bridge to the host on `wasm32`: the imports of host interface 0.3.16, and what the exports of
//! `plugin!` and `theme!` call (specs/024-extension-sdk research R3, R9; specs/025-theme-runtime). It is the only code of the
//! SDK that is not safe Rust, because calling an import is reachable only through FFI.

#![expect(
    unsafe_code,
    reason = "the host's functions are imports, reachable only through FFI (allowlist.toml)"
)]

use crate::dispatch::panic_line;
use crate::theme::{RouteHandler, Site};
use crate::{Handlers, Host, Level};

#[link(wasm_import_module = "whispercms:log")]
unsafe extern "C" {
    /// `write(level, address, length) -> result`.
    #[link_name = "write"]
    fn log_write(level: i32, address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:events")]
unsafe extern "C" {
    /// `read(address, capacity) -> length`.
    #[link_name = "read"]
    fn events_read(address: *mut u8, capacity: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:response")]
unsafe extern "C" {
    /// `propose(address, length) -> result`.
    #[link_name = "propose"]
    fn response_propose(address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:script")]
unsafe extern "C" {
    /// `propose(address, length) -> result`.
    #[link_name = "propose"]
    fn script_propose(address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:plugin-events")]
unsafe extern "C" {
    /// `emit(address, length) -> result`.
    #[link_name = "emit"]
    fn plugin_events_emit(address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:endpoint")]
unsafe extern "C" {
    /// `request(address, capacity) -> length`.
    #[link_name = "request"]
    fn endpoint_request(address: *mut u8, capacity: i32) -> i32;
    /// `message(address, capacity) -> length`.
    #[link_name = "message"]
    fn endpoint_message(address: *mut u8, capacity: i32) -> i32;
    /// `answer(head, head length, content, content length) -> result`.
    #[link_name = "answer"]
    fn endpoint_answer(head: *const u8, head_length: i32, content: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:services")]
unsafe extern "C" {
    /// `call(head, head length, message, message length) -> result`.
    #[link_name = "call"]
    fn services_call(head: *const u8, head_length: i32, message: *const u8, length: i32) -> i32;
    /// `outcome(address, capacity) -> length`.
    #[link_name = "outcome"]
    fn services_outcome(address: *mut u8, capacity: i32) -> i32;
    /// `content(address, capacity) -> length`.
    #[link_name = "content"]
    fn services_content(address: *mut u8, capacity: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:services-wait")]
unsafe extern "C" {
    /// `wait(head, head length, message, message length) -> result`.
    #[link_name = "wait"]
    fn services_wait(head: *const u8, head_length: i32, message: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:settings")]
unsafe extern "C" {
    /// `read(name, length, address, capacity) -> length`.
    #[link_name = "read"]
    fn settings_read(name: *const u8, length: i32, address: *mut u8, capacity: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:theme")]
unsafe extern "C" {
    /// `request(address, capacity) -> length`.
    #[link_name = "request"]
    fn theme_request(address: *mut u8, capacity: i32) -> i32;
    /// `found(address, capacity) -> length`.
    #[link_name = "found"]
    fn theme_found(address: *mut u8, capacity: i32) -> i32;
    /// `asset(name, length, address, capacity) -> length`.
    #[link_name = "asset"]
    fn theme_asset(name: *const u8, length: i32, address: *mut u8, capacity: i32) -> i32;
    /// `answer(address, length) -> result`.
    #[link_name = "answer"]
    fn theme_answer(address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:sitemap")]
unsafe extern "C" {
    #[link_name = "answer"]
    fn sitemap_answer(address: *const u8, length: i32) -> i32;
}

#[link(wasm_import_module = "whispercms:content")]
unsafe extern "C" {
    /// `find(address, length) -> length`.
    #[link_name = "find"]
    fn content_find(address: *const u8, length: i32) -> i32;
    /// `read(address, capacity) -> length`.
    #[link_name = "read"]
    fn content_read(address: *mut u8, capacity: i32) -> i32;
}

/// The length of `bytes` for the host; a shorter one is still within them.
fn length(bytes: &[u8]) -> i32 {
    i32::try_from(bytes.len()).unwrap_or(i32::MAX)
}

/// The host that a module runs in.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wasm;

impl Host for Wasm {
    fn write(&self, level: Level, text: &str) -> i32 {
        // A shorter length is still within the text.
        let length = i32::try_from(text.len()).unwrap_or(i32::MAX);
        // SAFETY: the host reads only the `length` bytes at `text.as_ptr()`, which are the text's
        // own, in this module's memory, and faults the invocation for any byte outside it (host
        // interface 0.3.0). It keeps no reference to them after it returns.
        unsafe { log_write(level.code(), text.as_ptr(), length) }
    }

    fn read(&self, into: &mut [u8]) -> i32 {
        // A smaller capacity is still within the buffer.
        let capacity = i32::try_from(into.len()).unwrap_or(i32::MAX);
        // SAFETY: the host writes at most `capacity` bytes at `into.as_mut_ptr()`, which `into`
        // owns exclusively here, in this module's memory, and only when the whole event fits; it
        // faults the invocation for any byte outside the memory (host interface 0.3.0). Any bytes
        // are a valid `u8`.
        unsafe { events_read(into.as_mut_ptr(), capacity) }
    }

    fn write_proposal(&self, proposal: &[u8]) -> i32 {
        // SAFETY: the host reads only the bytes of `proposal`, which are borrowed here, in this
        // module's memory, and faults the invocation for any byte outside it (host interface 0.3.2).
        // It keeps no reference to them after it returns.
        unsafe { response_propose(proposal.as_ptr(), length(proposal)) }
    }

    fn write_script(&self, proposal: &[u8]) -> i32 {
        // SAFETY: as in `write_proposal`.
        unsafe { script_propose(proposal.as_ptr(), length(proposal)) }
    }

    fn write_event(&self, event: &[u8]) -> i32 {
        // SAFETY: the host reads only the bytes of `event`, which are borrowed here, in this module's
        // memory, and faults the invocation for any byte outside it (host interface 0.3.4). It keeps no
        // reference to them after it returns.
        unsafe { plugin_events_emit(event.as_ptr(), length(event)) }
    }

    fn read_endpoint(&self, into: &mut [u8]) -> i32 {
        // SAFETY: the host writes at most `length(into)` bytes at `into.as_mut_ptr()`, which `into`
        // owns exclusively here, in this module's memory, and only when all of them fit; it faults the
        // invocation for any byte outside the memory (host interface 0.3.4). Any bytes are a valid `u8`.
        unsafe { endpoint_request(into.as_mut_ptr(), length(into)) }
    }

    fn read_message(&self, into: &mut [u8]) -> i32 {
        // SAFETY: as in `read_endpoint`.
        unsafe { endpoint_message(into.as_mut_ptr(), length(into)) }
    }

    fn write_answer(&self, head: &[u8], content: &[u8]) -> i32 {
        // SAFETY: the host reads only the bytes of `head` and `content`, which are borrowed here, in this
        // module's memory, and keeps no reference to them after it returns (host interface 0.3.4).
        unsafe {
            endpoint_answer(
                head.as_ptr(),
                length(head),
                content.as_ptr(),
                length(content),
            )
        }
    }

    fn write_call(&self, head: &[u8], message: &[u8]) -> i32 {
        // SAFETY: the host reads only the bytes of `head` and `message`, which are borrowed here, in this
        // module's memory, faults the invocation for any byte outside it, and keeps no reference to them
        // after it returns (host interface 0.3.5).
        unsafe {
            services_call(
                head.as_ptr(),
                length(head),
                message.as_ptr(),
                length(message),
            )
        }
    }

    fn write_wait(&self, head: &[u8], message: &[u8]) -> i32 {
        // SAFETY: as in `write_call`. While the host waits, nothing of this module runs.
        unsafe {
            services_wait(
                head.as_ptr(),
                length(head),
                message.as_ptr(),
                length(message),
            )
        }
    }

    fn read_outcome(&self, into: &mut [u8]) -> i32 {
        // SAFETY: as in `read_endpoint` (host interface 0.3.5).
        unsafe { services_outcome(into.as_mut_ptr(), length(into)) }
    }

    fn read_content(&self, into: &mut [u8]) -> i32 {
        // SAFETY: as in `read_outcome`.
        unsafe { services_content(into.as_mut_ptr(), length(into)) }
    }

    fn read_setting(&self, name: &str, into: &mut [u8]) -> i32 {
        let name = name.as_bytes();
        // SAFETY: the host reads only the bytes of `name`, which are borrowed here, keeps no reference to
        // them, and writes into `into` as in `read_endpoint` (host interface 0.3.6).
        unsafe { settings_read(name.as_ptr(), length(name), into.as_mut_ptr(), length(into)) }
    }

    fn write_lookup(&self, lookup: &[u8]) -> i32 {
        // SAFETY: as in `write_proposal` (host interface 0.3.1).
        unsafe { content_find(lookup.as_ptr(), length(lookup)) }
    }

    fn read_lookup(&self, into: &mut [u8]) -> i32 {
        // SAFETY: as in `read_endpoint` (host interface 0.3.1).
        unsafe { content_read(into.as_mut_ptr(), length(into)) }
    }

    fn write_sitemap(&self, answer: &[u8]) -> i32 {
        // SAFETY: as in `write_proposal` (host interface 0.3.15).
        unsafe { sitemap_answer(answer.as_ptr(), length(answer)) }
    }
}

impl Site for Wasm {
    fn read_request(&self, into: &mut [u8]) -> i32 {
        // SAFETY: the host writes at most `length(into)` bytes at `into.as_mut_ptr()`, which `into`
        // owns exclusively here, in this module's memory, and only when all of them fit; it faults the
        // invocation for any byte outside the memory (host interface 0.3.1). Any bytes are a valid `u8`.
        unsafe { theme_request(into.as_mut_ptr(), length(into)) }
    }

    fn read_found(&self, into: &mut [u8]) -> i32 {
        // SAFETY: as in `read_request`.
        unsafe { theme_found(into.as_mut_ptr(), length(into)) }
    }

    fn read_asset(&self, name: &str, into: &mut [u8]) -> i32 {
        let bytes = name.as_bytes();
        // SAFETY: the host reads only the bytes of `name`, which are borrowed here, keeps no reference
        // to them, and writes into `into` as in `read_request`.
        unsafe {
            theme_asset(
                bytes.as_ptr(),
                length(bytes),
                into.as_mut_ptr(),
                length(into),
            )
        }
    }

    fn answer(&self, answer: &[u8]) -> i32 {
        // SAFETY: the host reads only the bytes of `answer`, which are borrowed here, and keeps no
        // reference to them.
        unsafe { theme_answer(answer.as_ptr(), length(answer)) }
    }
}

/// Makes a panic write where it happened and its message at the error level.
fn report_panics() {
    std::panic::set_hook(Box::new(|info| {
        let (file, line) = info
            .location()
            .map_or(("<unknown>", 0), |at| (at.file(), at.line()));
        let message = info.payload_as_str().unwrap_or("Box<Any>");
        let _ = Wasm.error(&panic_line(file, line, message));
    }));
}

/// The body of `whispercms_start`.
#[doc(hidden)]
pub fn start_export(handlers: &Handlers<Wasm>) {
    report_panics();
    crate::dispatch::start(&Wasm, handlers);
}

/// The body of `whispercms_event`: traps when the event cannot be handled.
#[doc(hidden)]
pub fn event_export(event: i32, length: i32, handlers: &Handlers<Wasm>) {
    report_panics();
    if crate::dispatch::dispatch(&Wasm, event, length, handlers).is_err() {
        core::arch::wasm32::unreachable();
    }
}

/// The body of `whispercms_endpoint`: traps when the request cannot be answered.
#[doc(hidden)]
pub fn endpoint_export(number: i32, length: i32, handlers: &Handlers<Wasm>) {
    report_panics();
    if crate::dispatch::answer(&Wasm, number, length, handlers).is_err() {
        core::arch::wasm32::unreachable();
    }
}

/// The body of `whispercms_outcome`: traps when what came of a call cannot be read.
#[doc(hidden)]
pub fn outcome_export(number: i32, length: i32, handlers: &Handlers<Wasm>) {
    report_panics();
    if crate::dispatch::outcome(&Wasm, number, length, handlers).is_err() {
        core::arch::wasm32::unreachable();
    }
}

/// The body of `whispercms_route`: traps when the request cannot be answered.
#[doc(hidden)]
pub fn route_export(route: i32, length: i32, handlers: &[RouteHandler<Wasm>]) {
    report_panics();
    if crate::theme::route(&Wasm, route, length, handlers).is_err() {
        core::arch::wasm32::unreachable();
    }
}
