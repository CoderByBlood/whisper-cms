//! The bridge to the host on `wasm32`: the two imports of host interface 0.3.0, and what the
//! exports of `plugin!` call (specs/024-extension-sdk research R3, R9). It is the only code of the
//! SDK that is not safe Rust, because calling an import is reachable only through FFI.

#![expect(
    unsafe_code,
    reason = "the host's functions are imports, reachable only through FFI (allowlist.toml)"
)]

use crate::dispatch::panic_line;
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
