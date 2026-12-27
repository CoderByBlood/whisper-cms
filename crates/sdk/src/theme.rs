//! The theme API: the routes that a theme answers, what it is told, and what it answers
//! (specs/025-theme-runtime/contracts/sdk-rust.md).
//!
//! ```
//! use whispercms::theme::{Answer, Request, Site};
//!
//! fn post(_: &Request, _: &impl Site) -> Answer {
//!     Answer::page("post").value("post", "found.item")
//! }
//!
//! fn category(_: &Request, site: &impl Site) -> Answer {
//!     let Some(list) = site.found().listing() else {
//!         return Answer::page("404");
//!     };
//!     let name = list.term.map(|term| term.name);
//!     Answer::page("archive").with("heading", name).value("posts", "found.items")
//! }
//!
//! fn any(_: &Request, _: &impl Site) -> Answer {
//!     Answer::page("index").value("found", "found")
//! }
//!
//! whispercms::theme! {
//!     fallback: any,
//!     post: post,
//!     archive("categories"): category,
//! }
//! ```

mod answer;
mod feed;
mod found;
mod menu;
mod request;
mod section;
mod site;

use serde::Serialize;

use crate::dispatch::Failed;
use crate::sitemap::{Addition, Entry};

pub use crate::site::{Compared, Items, LookupError, Test};
pub use answer::Answer;
pub use feed::{Feed, Feeds};
pub use found::{
    Around, FieldValue, Found, Html, Item, Link, Listing, ListingLink, Media, Medium, Period,
    PostsPage, Term, Variant,
};
pub use menu::{MenuEntry, MenuState};
pub use request::{Request, SiteFacts};
#[doc(hidden)]
pub use section::{section, section_len};
pub use site::Site;

/// The versions of the host interface that themes need, which becomes the manifest's
/// `host_interface`.
///
/// ```
/// assert_eq!(whispercms::theme::HOST_INTERFACE, "^0.3.1");
/// ```
pub const HOST_INTERFACE: &str = "^0.3.1";

/// The handler of a route, given the site `S`.
pub type RouteHandler<S> = fn(&Request, &S) -> Answer;

/// `value` as JSON.
pub(crate) fn json(value: &impl Serialize) -> Vec<u8> {
    // Serializing the SDK's own types cannot fail: their keys are names.
    serde_json::to_vec(value).unwrap_or_default()
}

/// The entries of [`theme!`](crate::theme!) that have only a name, for the compiler to check that each
/// exists and is given once.
#[doc(hidden)]
#[derive(Debug)]
pub struct Named<S> {
    pub start: Option<fn(&S)>,
    pub home: Option<RouteHandler<S>>,
    pub post: Option<RouteHandler<S>>,
    pub page: Option<RouteHandler<S>>,
    pub author_archive: Option<RouteHandler<S>>,
    pub date_archive: Option<RouteHandler<S>>,
    pub search: Option<RouteHandler<S>>,
    pub not_found: Option<RouteHandler<S>>,
    pub feed: Option<RouteHandler<S>>,
    pub sitemap: Option<fn(&Entry, &S) -> bool>,
    pub sitemap_additions: Option<fn(&S) -> Vec<Addition>>,
}

impl<S> Named<S> {
    /// None of them.
    pub const NONE: Self = Self {
        start: None,
        home: None,
        post: None,
        page: None,
        author_archive: None,
        date_archive: None,
        search: None,
        not_found: None,
        feed: None,
        sitemap: None,
        sitemap_additions: None,
    };
}

/// The entry of [`theme!`](crate::theme!) that every theme has.
#[doc(hidden)]
#[derive(Debug)]
pub struct Required<S> {
    pub fallback: RouteHandler<S>,
}

/// The entries of [`theme!`](crate::theme!) that are of something, for the compiler to check that each
/// exists.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Of {
    pub item: (),
    pub listing: (),
    pub archive: (),
    pub address: (),
    pub feed: (),
}

impl Of {
    /// Of nothing yet.
    pub const NONE: Self = Self {
        item: (),
        listing: (),
        archive: (),
        address: (),
        feed: (),
    };
}

/// Calls the handler of the route numbered `route` among `handlers`, for a request whose data has
/// `length` bytes, and gives the host its answer. Only the exports of [`theme!`](crate::theme!) call
/// it.
///
/// # Errors
///
/// [`Failed`], after writing the reason at the error level, when there is no such handler, the request
/// cannot be read, or the answer cannot be written.
#[doc(hidden)]
pub fn route<S: Site>(
    site: &S,
    route: i32,
    length: i32,
    handlers: &[RouteHandler<S>],
) -> Result<(), Failed> {
    let capacity = usize::try_from(length).unwrap_or(0);
    let handler = usize::try_from(route).ok().and_then(|at| handlers.get(at));
    let handler = handler.ok_or_else(|| "the theme has no such route".to_owned());
    let answered = handler.and_then(|handler| {
        site::request(site, capacity)
            .map_err(|error| error.to_string())
            .and_then(|request| handler(&request, site).to_json())
    });
    answered
        .map(|answer| {
            let _: i32 = site.answer(&answer);
        })
        .map_err(|why| {
            let _ = site.error(&format!("route {route} could not be answered: {why}"));
            Failed
        })
}

/// Registers the theme's handlers: one for each route, a `fallback`, and `start` if there is one.
///
/// | Entry | The pages it answers |
/// |-------|----------------------|
/// | `fallback` | those without a handler of their own; every theme has it |
/// | `home` | the front page, and the pages after it |
/// | `post`, `page` | one post, one page |
/// | `item("recipes")`, `listing("recipes")` | an item, and the listing, of a type that the site declares |
/// | `archive("categories")` | the archive of a term of a taxonomy |
/// | `author_archive`, `date_archive` | the archive of an author, and of a year, a month, or a day |
/// | `search` | the page of a search |
/// | `not_found` | addresses with nothing at them |
/// | `address("/projects/{name}/")` | an address of the theme's own, with named segments |
/// | `feed` | the feeds of the site, in both formats, with [`Answer::feed`] |
/// | `feed("rss")`, `feed("atom")` | those in one format |
/// | `feed("rss", "/podcast/")` | a feed at an address of the theme's own |
///
/// `fallback` answers no feeds: those without an entry are made by WhisperCMS.
///
/// A handler is `fn(&Request, &impl Site) -> Answer`, and `start`, called once when a server starts, is
/// `fn(&impl Host)`.
///
/// `sitemap: keep` and `sitemap_additions: more` decide about [the sitemap](crate::sitemap): `fn(&Entry, &impl
/// Host) -> bool`, which gives `false` for an address to leave out, and `fn(&impl Host) -> Vec<Addition>`. They
/// are for the theme's own pages: what is said about content is gone with the theme, so that belongs in a plugin.
///
/// `settings: [Accent, Columns]` lists the [settings](crate::setting) that a site can give values, which
/// handlers can [read](crate::Host::setting), and which templates have as `settings`.
///
/// On `wasm32` it also exports `whispercms_route`, and `whispercms_start` when `start` is given, and
/// writes the custom section `whispercms-sdk`, from which `whisper extension build` writes the
/// manifest's `routes`, `settings`, and `host_interface`. A crate has one of `theme!` and
/// [`plugin!`](crate::plugin).
///
/// ```
/// use whispercms::Recorder;
/// use whispercms::theme::{Answer, Request, Site};
///
/// fn project(request: &Request, _: &impl Site) -> Answer {
///     Answer::page("project").with("name", request.segment("name"))
/// }
///
/// fn any(_: &Request, _: &impl Site) -> Answer {
///     Answer::page("index")
/// }
///
/// whispercms::theme! {
///     fallback: any,
///     address("/projects/{name}/"): project,
/// }
///
/// let request = Request::example("/projects/boat/").with_segment("name", "boat");
/// assert_eq!(project(&request, &Recorder::new()), Answer::page("project").with("name", "boat"));
/// ```
///
/// A theme with feeds of its own (`templates/podcast.xml` is the template):
///
/// ```
/// use whispercms::theme::{Answer, Request, Site};
///
/// fn any(_: &Request, _: &impl Site) -> Answer {
///     Answer::page("index")
/// }
///
/// fn podcast(_: &Request, _: &impl Site) -> Answer {
///     Answer::feed("podcast.xml").value("feed", "found")
/// }
///
/// whispercms::theme! {
///     fallback: any,
///     feed("rss"): podcast,
///     feed("atom", "/news/{name}/"): podcast,
/// }
/// ```
///
/// An entry that does not exist is an error naming it (E0560):
///
/// ```compile_fail,E0560
/// # use whispercms::theme::{Answer, Request, Site};
/// fn any(_: &Request, _: &impl Site) -> Answer { Answer::page("index") }
///
/// whispercms::theme! { fallback: any, front: any }
/// ```
///
/// ```compile_fail,E0560
/// # use whispercms::theme::{Answer, Request, Site};
/// fn any(_: &Request, _: &impl Site) -> Answer { Answer::page("index") }
///
/// whispercms::theme! { fallback: any, archives("tags"): any }
/// ```
///
/// Two handlers for one entry are an error (E0062):
///
/// ```compile_fail,E0062
/// # use whispercms::theme::{Answer, Request, Site};
/// fn any(_: &Request, _: &impl Site) -> Answer { Answer::page("index") }
///
/// whispercms::theme! { fallback: any, post: any, post: any }
/// ```
///
/// A theme without `fallback` is an error (E0063):
///
/// ```compile_fail,E0063
/// # use whispercms::theme::{Answer, Request, Site};
/// fn any(_: &Request, _: &impl Site) -> Answer { Answer::page("index") }
///
/// whispercms::theme! { post: any }
/// ```
#[macro_export]
macro_rules! theme {
    ($($entries:tt)*) => {
        $crate::__whispercms_theme!(@read [] [] $($entries)*);
    };
}

/// Takes `settings` out of the entries of [`theme!`], and sorts the others: `start`, `fallback`, the other names, and every route in order.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_theme {
    (@read [$($settings:tt)*] $entries:tt
        settings: [$($setting:ty),* $(,)?] $(, $($rest:tt)*)?) => {
        $crate::__whispercms_theme!(@read [$($settings)* $(($setting))*] $entries $($($rest)*)?);
    };
    (@read $settings:tt [$($entries:tt)*]
        $name:ident $(($($of:literal),+))? : $handler:expr $(, $($rest:tt)*)?) => {
        $crate::__whispercms_theme!(
            @read $settings [$($entries)* $name $(($($of),+))? : $handler,] $($($rest)*)?
        );
    };
    (@read [$(($setting:ty))*] [$($entries:tt)*]) => {
        $(impl $crate::Listed for $setting {})*

        /// What the manifest says of the theme's settings.
        #[cfg(target_arch = "wasm32")]
        const __WHISPERCMS_SETTINGS: &[$crate::__private::DeclaredSetting] =
            &[$(<$setting as $crate::Setting>::DECLARED),*];

        $crate::__whispercms_theme!(@scan [] [] [] [] [] $($entries)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] start : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)* start: $handler,] [$($fallback)*]
            [$($named)*] [$($routes)*] [$($guides)*] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] sitemap : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)*] [$($named)*] [$($routes)*]
            [$($guides)* (sitemap, decide, $handler)] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] sitemap_additions : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)*] [$($named)*] [$($routes)*]
            [$($guides)* (sitemap_additions, gather, $handler)] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] fallback : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)* fallback: $handler,]
            [$($named)*] [$($routes)* (fallback, "", $handler)] [$($guides)*] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] $name:ident : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)*]
            [$($named)* $name: $handler,] [$($routes)* ($name, "", $handler)] [$($guides)*] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] $name:ident ($of:literal) : $handler:expr, $($rest:tt)*) => {
        const _: $crate::theme::Of = $crate::theme::Of { $name: (), ..$crate::theme::Of::NONE };
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)*] [$($named)*]
            [$($routes)* ($name, $of, $handler)] [$($guides)*] $($rest)*);
    };
    (@scan [$($start:tt)*] [$($fallback:tt)*] [$($named:tt)*] [$($routes:tt)*]
        [$($guides:tt)*] feed ($format:literal, $address:literal) : $handler:expr, $($rest:tt)*) => {
        $crate::__whispercms_theme!(@scan [$($start)*] [$($fallback)*] [$($named)*]
            [$($routes)* (feed, concat!($format, " ", $address), $handler)] [$($guides)*] $($rest)*);
    };
    (@scan [$($start:ident : $started:expr,)*] [$($fallback:ident : $any:expr,)*]
        [$($named:ident : $handler:expr,)*] [$(($name:ident, $of:expr, $route:expr))*]
        [$(($guide:ident, $does:ident, $guiding:expr))*]) => {
        /// The theme's handlers, which `whispercms::theme!` registered, in the order of its routes.
        #[doc(hidden)]
        // A table that names every entry leaves nothing for `..Named::NONE` to fill.
        #[allow(clippy::needless_update)]
        pub fn __whispercms_routes<S: $crate::theme::Site>()
        -> ::std::vec::Vec<$crate::theme::RouteHandler<S>> {
            let _ = $crate::theme::Required::<S> { $($fallback: $any,)* };
            let _ = $crate::theme::Named::<S> {
                $($start: ::core::option::Option::Some($started),)*
                $($named: ::core::option::Option::Some($handler),)*
                $($guide: ::core::option::Option::Some($guiding),)*
                ..$crate::theme::Named::NONE
            };
            let routes: [$crate::theme::RouteHandler<S>; _] = [$($route),*];
            ::std::vec::Vec::from(routes)
        }

        $($crate::__whispercms_theme!(@start $start $started);)*
        $crate::__whispercms_theme!(@guide $(($guide, $does, $guiding))*);

        /// Called by the host for each request that a route of the theme answers.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_route(route: i32, length: i32) {
            $crate::__private::route_export(
                route,
                length,
                &__whispercms_routes::<$crate::__private::Wasm>(),
            );
        }

        /// The theme's routes, for `whisper extension build`.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(link_section = "whispercms-sdk")]
        #[used]
        static __WHISPERCMS_SDK:
            [u8; $crate::theme::section_len(
                &[$(stringify!($guide)),*], &[$((stringify!($name), $of)),*], __WHISPERCMS_SETTINGS
            )] = $crate::theme::section(
                &[$(stringify!($guide)),*], &[$((stringify!($name), $of)),*], __WHISPERCMS_SETTINGS
            );
    };
    (@guide) => {};
    (@guide $(($guide:ident, $does:ident, $handler:expr))+) => {
        /// What the theme decides about the sitemap, which `whispercms::theme!` registered.
        #[doc(hidden)]
        pub fn __whispercms_handlers<H: $crate::theme::Site>() -> $crate::Handlers<H> {
            $crate::Handlers {
                $($guide: ::core::option::Option::Some(
                    |host, data| $crate::__private::$does(host, data, $handler)
                ),)+
                ..$crate::Handlers::NONE
            }
        }

        /// Called by the host for each question about the sitemap.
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
    (@start $start:ident $handler:expr) => {
        /// Called by the host once when a server starts.
        #[cfg(target_arch = "wasm32")]
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "C" fn whispercms_start() {
            $crate::__private::start_export(&$crate::Handlers {
                start: ::core::option::Option::Some($handler),
                ..$crate::Handlers::NONE
            });
        }
    };
}
