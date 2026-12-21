//! `plugin!`, which registers a plugin's handlers and, on `wasm32`, exports them to the host
//! (specs/024-extension-sdk research R3, R4).
//!
//! The exports must have the names that the host calls, and the custom section must be in the
//! module, which Rust allows only with `#[unsafe(no_mangle)]` and `#[unsafe(link_section)]`. The
//! expansion marks these items `#[allow(unsafe_code)]`, so that an author's crate may
//! `deny(unsafe_code)` and still build; it cannot `forbid` it, which no item can lower.

/// Registers the plugin's handlers: `start`, and one handler for each event that it handles.
///
/// Every entry is optional, and each is given at most once. The events are `request_received`,
/// `content_resolved`, `response_answering`, `response_sent`, `system_started`, and
/// `system_stopping`. A handler takes its event's data and the host: `fn(&RequestReceived, &impl
/// Host)`; `start` takes only the host.
///
/// On `wasm32` it also exports `whispercms_event` when any event is handled, and `whispercms_start`
/// when `start` is given, and writes the custom section `whispercms-sdk`, from which
/// `whisper extension build` writes the manifest's `events` and `host_interface`. Each invocation
/// first makes a panic write its message to the log at the error level, and then the module traps.
///
/// ```
/// use whispercms::{Host, Recorder, RequestReceived, SystemStarted};
///
/// fn on_start(host: &impl Host) {
///     let _ = host.info("ready");
/// }
///
/// fn on_request(request: &RequestReceived, host: &impl Host) {
///     let _ = host.info(&request.path);
/// }
///
/// fn on_started(started: &SystemStarted, host: &impl Host) {
///     let _ = host.debug(&started.commit);
/// }
///
/// whispercms::plugin! {
///     start: on_start,
///     request_received: on_request,
///     system_started: on_started,
/// }
///
/// let host = Recorder::new();
/// on_request(&RequestReceived::example("/hello"), &host);
/// assert_eq!(host.lines(), [(whispercms::Level::Info, "/hello".to_owned())]);
/// ```
///
/// An event that does not exist is an error naming it (E0560):
///
/// ```compile_fail,E0560
/// fn on_request(_: &whispercms::RequestReceived, _: &impl whispercms::Host) {}
///
/// whispercms::plugin! {
///     request_recieved: on_request,
/// }
/// ```
///
/// A handler for another event's data is an error at the handler (E0308):
///
/// ```compile_fail,E0308
/// fn on_sent(_: &whispercms::ResponseSent, _: &impl whispercms::Host) {}
///
/// whispercms::plugin! {
///     request_received: on_sent,
/// }
/// ```
///
/// Two handlers for one event are an error pointing at both (E0062):
///
/// ```compile_fail,E0062
/// fn first(_: &whispercms::RequestReceived, _: &impl whispercms::Host) {}
/// fn second(_: &whispercms::RequestReceived, _: &impl whispercms::Host) {}
///
/// whispercms::plugin! {
///     request_received: first,
///     request_received: second,
/// }
/// ```
#[macro_export]
macro_rules! plugin {
    ($($name:ident : $handler:expr),* $(,)?) => {
        /// The plugin's handlers, which `whispercms::plugin!` registered.
        #[doc(hidden)]
        // A table that names every handler leaves nothing for `..Handlers::NONE` to fill.
        #[allow(clippy::needless_update)]
        pub fn __whispercms_handlers<H: $crate::Host>() -> $crate::Handlers<H> {
            $crate::Handlers {
                $($name: ::core::option::Option::Some($handler),)*
                ..$crate::Handlers::NONE
            }
        }

        $crate::__whispercms_exports!(@scan [] [] $($name)*);
    };
}

/// The exports and the custom section of [`plugin!`], on `wasm32`.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_exports {
    (@scan [$($start:ident)?] [$($event:ident)*] start $($rest:ident)*) => {
        $crate::__whispercms_exports!(@scan [start] [$($event)*] $($rest)*);
    };
    (@scan [$($start:ident)?] [$($event:ident)*] $name:ident $($rest:ident)*) => {
        $crate::__whispercms_exports!(@scan [$($start)?] [$($event)* $name] $($rest)*);
    };
    (@scan [$($start:ident)?] [$($event:ident)*]) => {
        $crate::__whispercms_exports!(@start $($start)?);
        $crate::__whispercms_exports!(@event $($event)*);
        $crate::__whispercms_exports!(@section $($event)*);
    };
    (@start) => {};
    (@start start) => {
        /// Called by the host once when a server starts.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_start() {
            $crate::__private::start_export(
                &__whispercms_handlers::<$crate::__private::Wasm>(),
            );
        }
    };
    (@event) => {};
    (@event $($event:ident)+) => {
        /// Called by the host for each event that the plugin handles.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_event(event: i32, length: i32) {
            $crate::__private::event_export(
                event,
                length,
                &__whispercms_handlers::<$crate::__private::Wasm>(),
            );
        }
    };
    (@section $($event:ident)*) => {
        /// What the plugin handles, for `whisper extension build`.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(link_section = "whispercms-sdk")]
        #[used]
        static __WHISPERCMS_SDK: [u8; $crate::__private::section_len(&[$(stringify!($event)),*])] =
            $crate::__private::section(&[$(stringify!($event)),*]);
    };
}
