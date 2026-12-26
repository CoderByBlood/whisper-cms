//! What a handler is told of a request.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Feeds, MenuState};
use crate::RequestHeaders;

/// The site that is shown.
///
/// ```
/// use whispercms::theme::Request;
///
/// assert_eq!(Request::example("/about/").site.home, "/");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteFacts {
    /// Its title.
    pub title: String,
    /// What it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Its whole address, such as `https://example.com/`.
    pub address: String,
    /// The path that all its addresses begin with, such as `/`.
    pub home: String,
    /// Its time zone, such as `Europe/Lisbon`.
    pub time_zone: String,
    /// Its language, such as `en` or `pt-BR`, if it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The address of its search page, such as `/search/`, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// The addresses of the feeds of its posts, if it has feeds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feeds: Option<Feeds>,
}

/// A request that a route answers. It has nothing that tells who asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    /// The route, as the manifest has it without its method: a kind of page, `fallback`, or an
    /// address such as `/projects/{name}/`.
    pub route: String,
    /// The method of the route, `GET`, also when a visitor asks only for the headers.
    pub method: String,
    /// The path that was asked for, such as `/projects/boat/`.
    pub path: String,
    /// The query, by names; a name may have several values. Use [`Request::query`] for the first.
    pub query: BTreeMap<String, Vec<String>>,
    /// What the named segments of the route's address are, decoded.
    pub segments: BTreeMap<String, String>,
    /// The headers that the host passes.
    pub headers: RequestHeaders,
    /// The values that the host cut or left out, such as `query`.
    pub cut: Vec<String>,
    /// The status that the page will have because a plugin proposed it. Use [`Request::status`].
    pub status: Option<u16>,
    /// When it arrived, such as `2026-12-21T09:00:00Z`. What is published is as of this moment.
    pub moment: String,
    /// The site.
    pub site: SiteFacts,
    /// What was found: a kind of page, or `address` for an address of the theme's own.
    pub found: String,
    /// What each location that the theme declares has, by its name; nothing in a feed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub menus: BTreeMap<String, MenuState>,
}

impl Request {
    /// The first value called `name` in the query.
    ///
    /// ```
    /// use whispercms::theme::Request;
    ///
    /// let mut request = Request::example("/search/");
    /// request.query.insert("q".to_owned(), vec!["boats".to_owned()]);
    /// assert_eq!((request.query("q"), request.query("p")), (Some("boats"), None));
    /// ```
    #[must_use]
    pub fn query(&self, name: &str) -> Option<&str> {
        let values = self.query.get(name);
        values.and_then(|values| values.first()).map(String::as_str)
    }

    /// The segment of the path that the route's address calls `name`.
    ///
    /// ```
    /// use whispercms::theme::Request;
    ///
    /// let request = Request::example("/projects/boat/").with_segment("name", "boat");
    /// assert_eq!((request.segment("name"), request.segment("year")), (Some("boat"), None));
    /// ```
    #[must_use]
    pub fn segment(&self, name: &str) -> Option<&str> {
        self.segments.get(name).map(String::as_str)
    }

    /// The status that the page will have whatever the answer says, such as 410, because a plugin
    /// proposed it and the theme accepts it. The route is then that of what was not found.
    ///
    /// ```
    /// use whispercms::theme::Request;
    ///
    /// let mut request = Request::example("/old/");
    /// assert_eq!(request.status(), None);
    /// request.status = Some(410);
    /// assert_eq!(request.status(), Some(410));
    /// ```
    #[must_use]
    pub const fn status(&self) -> Option<u16> {
        self.status
    }

    /// A request for `path`, for native tests.
    #[must_use]
    pub fn example(path: &str) -> Self {
        Self {
            route: "fallback".to_owned(),
            method: "GET".to_owned(),
            path: path.to_owned(),
            moment: "2026-12-21T09:00:00Z".to_owned(),
            site: SiteFacts {
                title: "Example".to_owned(),
                address: "https://example.com/".to_owned(),
                home: "/".to_owned(),
                time_zone: "UTC".to_owned(),
                ..SiteFacts::default()
            },
            ..Self::default()
        }
    }

    /// The same request, whose segment `name` is `value`.
    #[must_use]
    pub fn with_segment(mut self, name: &str, value: &str) -> Self {
        self.segments.insert(name.to_owned(), value.to_owned());
        self
    }
}
