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
/// `content_resolved`, `response_answering`, `response_sent`, `system_started`,
/// `system_stopping`, and `content_changed`. A handler takes its event's data and the host: `fn(&RequestReceived, &impl
/// Host)`; `start` takes only the host.
///
/// Two more entries are about [events of plugins](crate::event): `emits: [ProductViewed]` lists the types
/// of those that this plugin emits, and `events: [ProductViewed => on_viewed]` the types of those that it
/// listens to, each with its handler.
///
/// Another is about [endpoints](crate::endpoint): `endpoints: [OrderPaid => order_paid]` lists the
/// addresses at which the plugin answers, each with its handler, `fn(&EndpointRequest, &impl Host) ->
/// Answer`.
///
/// Another is about [services](crate::service) of others: `services: [Mail, Payments] => answered` lists
/// those that the plugin calls, and the handler that is told what came of each call, `fn(&Outcome, &impl
/// Host)`.
///
/// `sitemap: keep` and `sitemap_additions: more` decide about [the sitemap](crate::sitemap): `fn(&Entry, &impl
/// Host) -> bool`, which gives `false` for an address to leave out, and `fn(&impl Host) -> Vec<Addition>`.
///
/// `settings: [Currency, Days]` lists the [settings](crate::setting) that a site can give values, which every
/// handler can [read](crate::Host::setting).
///
/// On `wasm32` it also exports `whispercms_event` when any event is handled, `whispercms_endpoint`
/// when there are endpoints, `whispercms_outcome` when there are services, and `whispercms_start` when `start` is given, and writes the custom section `whispercms-sdk`, from which
/// `whisper extension build` writes the manifest's `events`, `emits`, `listens`,
/// `endpoints`, `services`, `settings`, and `host_interface`. Each invocation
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
    ($($entries:tt)*) => {
        $crate::__whispercms_plugin!([] [] [] [] [] [] $($entries)*);
    };
}

/// Reads the entries of [`plugin!`] one by one: into the handlers, the types that are emitted, those that
/// are listened to, and those of the endpoints.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_plugin {
    ([$($handlers:tt)*] [$($emits:tt)*] $listens:tt $endpoints:tt $services:tt $settings:tt
        emits: [$($event:ty),* $(,)?] $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)*] [$($emits)* $(($event))*] $listens $endpoints $services $settings $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt [$($listens:tt)*] $endpoints:tt $services:tt $settings:tt
        events: [$($event:ty => $handler:expr),+ $(,)?] $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)* (plugin_events __whispercms_plugin_events)] $emits
            [$($listens)* $(($event, $handler))+] $endpoints $services $settings $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt $listens:tt [$($endpoints:tt)*] $services:tt $settings:tt
        endpoints: [$($endpoint:ty => $handler:expr),+ $(,)?] $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)* (endpoints __whispercms_answer)] $emits $listens
            [$($endpoints)* $(($endpoint, $handler))+] $services $settings $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt $listens:tt $endpoints:tt [$($services:tt)*] $settings:tt
        services: [$($service:ty),+ $(,)?] => $handler:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)* (services $handler)] $emits $listens $endpoints
            [$($services)* $(($service))+] $settings $($($rest)*)?
        );
    };
    ($handlers:tt $emits:tt $listens:tt $endpoints:tt $services:tt [$($settings:tt)*]
        settings: [$($setting:ty),* $(,)?] $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            $handlers $emits $listens $endpoints $services [$($settings)* $(($setting))*]
            $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt $listens:tt $endpoints:tt $services:tt $settings:tt
        sitemap: $handler:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)* (sitemap |host, data| $crate::__private::decide(host, data, $handler))]
            $emits $listens $endpoints $services $settings $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt $listens:tt $endpoints:tt $services:tt $settings:tt
        sitemap_additions: $handler:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)*
                (sitemap_additions |host, data| $crate::__private::gather(host, data, $handler))]
            $emits $listens $endpoints $services $settings $($($rest)*)?
        );
    };
    ([$($handlers:tt)*] $emits:tt $listens:tt $endpoints:tt $services:tt $settings:tt
        $name:ident : $handler:expr $(, $($rest:tt)*)?
    ) => {
        $crate::__whispercms_plugin!(
            [$($handlers)* ($name $handler)] $emits $listens $endpoints $services
            $settings $($($rest)*)?
        );
    };
    ([$(($name:ident $handler:expr))*] [$(($emits:ty))*] [$(($listens:ty, $listener:expr))*]
        [$(($endpoint:ty, $answerer:expr))*] [$(($service:ty))*] [$(($setting:ty))*]) => {
        $(impl $crate::Listed for $setting {})*
        $(
            impl $crate::Emits for $emits {}
            const _: () = ::core::assert!(
                !$crate::__private::of_another(&<$emits as $crate::PluginEvent>::DECLARED),
                "a plugin emits only its own events, which are named without a plugin"
            );
        )*
        $(
            const _: () = ::core::assert!(
                $crate::__private::of_another(&<$listens as $crate::PluginEvent>::DECLARED),
                "a plugin listens to other plugins, whose events are named as in \
                 `acme/shop:product.viewed`"
            );
        )*

        const _: () = $crate::__private::check_services(
            &[$(<$service as $crate::Service>::DECLARED),*]
        );

        $crate::__whispercms_listeners!($(($listens, $listener))*);
        $crate::__whispercms_answerers!($(($endpoint, $answerer))*);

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

        $crate::__whispercms_exports!(
            @scan [] [] [$(<$emits as $crate::PluginEvent>::DECLARED,)*
                $(<$listens as $crate::PluginEvent>::DECLARED,)*]
            [$(<$endpoint as $crate::Endpoint>::DECLARED,)*]
            [$(<$service as $crate::Service>::DECLARED,)*]
            [$(<$setting as $crate::Setting>::DECLARED,)*] $($name)*
        );
    };
}

/// What handles the events of other plugins, if [`plugin!`] lists any.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_listeners {
    () => {};
    ($(($event:ty, $handler:expr))+) => {
        /// Calls the handler of the plugin event called `event`, if there is one.
        fn __whispercms_plugin_events<H: $crate::Host>(
            host: &H,
            event: &str,
            values: &$crate::__private::Values,
        ) -> ::core::result::Result<(), $crate::ReadError> {
            $(
                if event == <$event as $crate::PluginEvent>::NAME {
                    let handler: $crate::Handler<$event, H> = $handler;
                    let event = <$event as $crate::PluginEvent>::from_values(values)?;
                    handler(&event, host);
                    return ::core::result::Result::Ok(());
                }
            )+
            ::core::result::Result::Ok(())
        }
    };
}

/// What answers at the endpoints, if [`plugin!`] lists any.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_answerers {
    () => {};
    ($(($endpoint:ty, $handler:expr))+) => {
        /// What the manifest says of the endpoints.
        const __WHISPERCMS_ENDPOINTS: &[$crate::__private::DeclaredEndpoint] =
            &[$(<$endpoint as $crate::Endpoint>::DECLARED),+];

        // Stops the compiler when two have the same name, also when nothing calls the handlers.
        $(
            const _: i32 = $crate::__private::endpoint_number(
                <$endpoint as $crate::Endpoint>::NAME,
                __WHISPERCMS_ENDPOINTS,
            );
        )+

        /// Calls the handler of the endpoint numbered `number`, if there is one.
        fn __whispercms_answer<H: $crate::Host>(
            host: &H,
            number: i32,
            request: &$crate::EndpointRequest,
        ) -> ::core::option::Option<$crate::Answer> {
            $(
                if number == const {
                    $crate::__private::endpoint_number(
                        <$endpoint as $crate::Endpoint>::NAME,
                        __WHISPERCMS_ENDPOINTS,
                    )
                } {
                    let handler: fn(&$crate::EndpointRequest, &H) -> $crate::Answer = $handler;
                    return ::core::option::Option::Some(handler(request, host));
                }
            )+
            ::core::option::Option::None
        }
    };
}

/// The exports and the custom section of [`plugin!`], on `wasm32`.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_exports {
    (@scan [$($start:ident)?] [$($event:ident)*] $declared:tt $endpoints:tt $services:tt $settings:tt start $($rest:ident)*) => {
        $crate::__whispercms_exports!(@scan [start] [$($event)*] $declared $endpoints $services $settings $($rest)*);
    };
    (@scan [$($start:ident)?] [$($event:ident)*] $declared:tt $endpoints:tt $services:tt $settings:tt
        endpoints $($rest:ident)*
    ) => {
        $crate::__whispercms_exports!(@scan [$($start)?] [$($event)*] $declared $endpoints $services $settings $($rest)*);
    };
    (@scan [$($start:ident)?] [$($event:ident)*] $declared:tt $endpoints:tt $services:tt $settings:tt
        services $($rest:ident)*
    ) => {
        $crate::__whispercms_exports!(
            @scan [$($start)?] [$($event)*] $declared $endpoints $services $settings $($rest)*
        );
    };
    (@scan [$($start:ident)?] [$($event:ident)*] $declared:tt $endpoints:tt $services:tt $settings:tt $name:ident $($rest:ident)*) => {
        $crate::__whispercms_exports!(@scan [$($start)?] [$($event)* $name] $declared $endpoints $services $settings $($rest)*);
    };
    (@scan [$($start:ident)?] [$($event:ident)*] $declared:tt $endpoints:tt $services:tt $settings:tt) => {
        $crate::__whispercms_exports!(@start $($start)?);
        $crate::__whispercms_exports!(@event $($event)*);
        $crate::__whispercms_exports!(@endpoint $endpoints);
        $crate::__whispercms_exports!(@outcome $services);
        $crate::__whispercms_exports!(@section $declared $endpoints $services $settings $($event)*);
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
    (@endpoint []) => {};
    (@endpoint $endpoints:tt) => {
        /// Called by the host for each request to an endpoint of the plugin.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_endpoint(number: i32, length: i32) {
            $crate::__private::endpoint_export(
                number,
                length,
                &__whispercms_handlers::<$crate::__private::Wasm>(),
            );
        }
    };
    (@outcome []) => {};
    (@outcome $services:tt) => {
        /// Called by the host for each call to a service that has ended.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_outcome(number: i32, length: i32) {
            $crate::__private::outcome_export(
                number,
                length,
                &__whispercms_handlers::<$crate::__private::Wasm>(),
            );
        }
    };
    (@section $declared:tt $endpoints:tt $services:tt $settings:tt $($event:ident)*) => {
        /// What the plugin handles, for `whisper extension build`.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(link_section = "whispercms-sdk")]
        #[used]
        static __WHISPERCMS_SDK:
            [u8; $crate::__private::section_len(
                &[$(stringify!($event)),*], &$declared, &$endpoints, &$services, &$settings
            )] = $crate::__private::section(&[$(stringify!($event)),*], &$declared, &$endpoints, &$services, &$settings);
    };
}
