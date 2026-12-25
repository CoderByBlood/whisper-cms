//! The routes of a theme, as its manifest lists them (research R2).

use std::fmt;

use super::{PageKind, RoutePattern};
use crate::address::{Matched, RequestPath};
use crate::feed::FeedFormat;

/// The method of a route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RouteMethod {
    /// `GET`, which also answers `HEAD`.
    #[default]
    Get,
}

impl RouteMethod {
    /// The method as HTTP writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
        }
    }
}

/// What a route answers.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RouteTarget {
    /// Pages of a kind.
    Kind(PageKind),
    /// Pages of every kind that has no route of its own.
    Fallback,
    /// An address of the theme's own.
    Address(RoutePattern),
    /// The feeds of the site, in one format or in both (specs/031-feeds research R9).
    Feed(Option<FeedFormat>),
    /// A feed in this format at an address of the theme's own.
    OwnFeed(FeedFormat, RoutePattern),
}

impl RouteTarget {
    /// The addresses of the theme's own that it answers, if any.
    #[must_use]
    pub const fn pattern(&self) -> Option<&RoutePattern> {
        match self {
            Self::Address(pattern) | Self::OwnFeed(_, pattern) => Some(pattern),
            Self::Kind(_) | Self::Fallback | Self::Feed(_) => None,
        }
    }

    /// Whether it answers feeds, which only an XML template can make.
    #[must_use]
    pub const fn is_feed(&self) -> bool {
        matches!(self, Self::Feed(_) | Self::OwnFeed(..))
    }

    /// Whether it answers pages of `kind`, and how closely: 1 for a route of the kind itself, and 0 for
    /// one of others too.
    fn answers(&self, kind: &PageKind) -> Option<u8> {
        match (self, kind) {
            (Self::Feed(None), PageKind::Feed(_)) => Some(0),
            (Self::Feed(Some(own)), PageKind::Feed(format)) => (own == format).then_some(1),
            // Whatever a theme does for all other pages makes no feed.
            (_, PageKind::Feed(_)) => None,
            (Self::Kind(own), kind) => (own == kind).then_some(1),
            (Self::Fallback, _) => Some(0),
            _ => None,
        }
    }
}

impl fmt::Display for RouteTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind(kind) => kind.fmt(f),
            Self::Fallback => f.write_str("fallback"),
            Self::Address(pattern) => pattern.fmt(f),
            Self::Feed(None) => f.write_str("feed"),
            Self::Feed(Some(format)) => write!(f, "feed:{format}"),
            Self::OwnFeed(format, pattern) => write!(f, "feed:{format} {pattern}"),
        }
    }
}

/// One route: a method and a target, written `GET post`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Route {
    /// The method.
    pub method: RouteMethod,
    /// What it answers.
    pub target: RouteTarget,
}

/// Why a route, or a list of them, is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RouteProblem {
    /// It is not written as a route is.
    #[error("{reason}")]
    Syntax {
        /// What is wrong.
        reason: &'static str,
    },
    /// Its method is not one that routes have.
    #[error("the only method of a route is `GET`")]
    Method,
    /// It names no page kind, or one with a name that no type or taxonomy can have.
    #[error(
        "there is no such page kind; there are `home`, `post`, `page`, `item:<type>`, \
         `listing:<type>`, `archive:<taxonomy>`, `author-archive`, `date-archive`, `search`, \
         `not-found`, `fallback`, `feed`, `feed:rss`, `feed:atom`, and addresses, which begin with `/`"
    )]
    Kind,
    /// It is below an address that is the host's.
    #[error("addresses below `/_whisper/` and `/assets/` are the host's")]
    Reserved,
    /// Another route has the same target.
    #[error("the route `{first}` is there already")]
    Twice {
        /// The other one.
        first: Route,
    },
    /// Another route matches some of the same addresses.
    #[error("some addresses would also be those of the route `{first}`")]
    Overlap {
        /// The other one.
        first: Route,
    },
    /// There are more than [`Routes::MAX`].
    #[error("a theme may have at most {} routes", Routes::MAX)]
    TooMany,
    /// None is `fallback`.
    #[error("a theme must have the route `GET fallback`, which answers what no other one does")]
    NoFallback,
}

impl Route {
    /// The route of `target` for `GET`.
    #[must_use]
    pub const fn get(target: RouteTarget) -> Self {
        Self {
            method: RouteMethod::Get,
            target,
        }
    }

    /// Reads a route, such as `GET post` or `GET /projects/{name}/`.
    ///
    /// ```
    /// use domain::theme::{Route, RouteProblem};
    ///
    /// assert_eq!(Route::parse("GET post").map(|one| one.to_string()), Ok("GET post".to_owned()));
    /// assert_eq!(Route::parse("POST post"), Err(RouteProblem::Method));
    /// assert_eq!(Route::parse("GET posts"), Err(RouteProblem::Kind));
    /// assert!(Route::parse("GET feed:rss /podcast/").is_ok());
    /// ```
    ///
    /// # Errors
    ///
    /// [`RouteProblem::Syntax`], [`RouteProblem::Method`], [`RouteProblem::Kind`], and
    /// [`RouteProblem::Reserved`].
    pub fn parse(text: &str) -> Result<Self, RouteProblem> {
        let (method, target) = text.split_once(' ').ok_or(RouteProblem::Syntax {
            reason: "a route must be a method, one space, and a target, such as `GET post`",
        })?;
        if method != RouteMethod::Get.as_str() {
            return Err(RouteProblem::Method);
        }
        parse_target(target).map(Self::get)
    }
}

/// Reads the target of a route.
fn parse_target(text: &str) -> Result<RouteTarget, RouteProblem> {
    if text.starts_with('/') {
        return RoutePattern::parse(text).map(RouteTarget::Address);
    }
    if text == "fallback" {
        return Ok(RouteTarget::Fallback);
    }
    if text == "feed" {
        return Ok(RouteTarget::Feed(None));
    }
    if let Some(feed) = text.strip_prefix("feed:") {
        let (format, address) = feed
            .split_once(' ')
            .map_or((feed, None), |(format, address)| (format, Some(address)));
        let format = FeedFormat::parse(format).ok_or(RouteProblem::Kind)?;
        return match address {
            None => Ok(RouteTarget::Feed(Some(format))),
            Some(address) => {
                RoutePattern::parse(address).map(|address| RouteTarget::OwnFeed(format, address))
            }
        };
    }
    PageKind::parse(text)
        .map(RouteTarget::Kind)
        .ok_or(RouteProblem::Kind)
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method.as_str(), self.target)
    }
}

/// The routes of a theme, in the order that gives each its number, which the host passes to
/// `whispercms_route`: 1 to [`Routes::MAX`], no two for the same request, and one the fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routes {
    routes: Vec<Route>,
}

/// A problem of a list of routes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutesProblem {
    /// The position in the list of the route that has it; `None` for one of the whole list.
    pub at: Option<usize>,
    /// The problem.
    pub problem: RouteProblem,
}

impl Routes {
    /// The most routes of a theme.
    pub const MAX: usize = 200;

    /// Checks the routes of a theme together.
    ///
    /// ```
    /// use domain::theme::{Route, RouteProblem, Routes};
    ///
    /// let route = |text| Route::parse(text).unwrap();
    /// assert!(Routes::new(vec![route("GET post"), route("GET fallback")]).is_ok());
    /// let missing = Routes::new(vec![route("GET post")]).unwrap_err();
    /// assert_eq!(missing[0].problem, RouteProblem::NoFallback);
    /// ```
    ///
    /// # Errors
    ///
    /// Every problem: [`RouteProblem::Twice`] and [`RouteProblem::Overlap`] of each route with the
    /// first one before it that it conflicts with, [`RouteProblem::TooMany`], and
    /// [`RouteProblem::NoFallback`].
    pub fn new(routes: Vec<Route>) -> Result<Self, Vec<RoutesProblem>> {
        if routes.len() > Self::MAX {
            return Err(vec![RoutesProblem {
                at: None,
                problem: RouteProblem::TooMany,
            }]);
        }
        let conflicts = routes.iter().enumerate().filter_map(|(at, route)| {
            routes
                .iter()
                .take(at)
                .find_map(|first| conflict(first, route))
                .map(|problem| RoutesProblem {
                    at: Some(at),
                    problem,
                })
        });
        let mut problems: Vec<_> = conflicts.collect();
        let fallback = routes
            .iter()
            .any(|route| route.target == RouteTarget::Fallback);
        if !fallback {
            problems.push(RoutesProblem {
                at: None,
                problem: RouteProblem::NoFallback,
            });
        }
        if problems.is_empty() {
            Ok(Self { routes })
        } else {
            Err(problems)
        }
    }

    /// The routes, in the order of their numbers.
    #[must_use]
    pub fn all(&self) -> &[Route] {
        &self.routes
    }

    /// The number and the target of the route that answers pages of `kind`: its own, or the
    /// fallback. The fallback answers no feeds, so a theme without a route for those has none; one for both
    /// formats gives way to one for `kind`'s.
    #[must_use]
    pub fn choose(&self, kind: &PageKind) -> Option<(usize, &RouteTarget)> {
        let targets = self.routes.iter().map(|route| &route.target).enumerate();
        let answering = targets.filter_map(|(number, target)| {
            let closeness = target.answers(kind)?;
            Some((closeness, number, target))
        });
        let closest = answering.max_by_key(|(closeness, ..)| *closeness);
        closest.map(|(_, number, target)| (number, target))
    }

    /// The number and the target of the route whose address `request` is at, if there is one, and
    /// what it matched.
    #[must_use]
    pub fn address(&self, request: &RequestPath) -> Option<(usize, &RouteTarget, Matched)> {
        self.routes.iter().enumerate().find_map(|(number, route)| {
            let matched = route.target.pattern()?.matches(request)?;
            Some((number, &route.target, matched))
        })
    }
}

/// How `route` conflicts with `first`, which comes before it.
fn conflict(first: &Route, route: &Route) -> Option<RouteProblem> {
    if first.target == route.target {
        return Some(RouteProblem::Twice {
            first: first.clone(),
        });
    }
    let (one, another) = (first.target.pattern()?, route.target.pattern()?);
    one.overlaps(another).then(|| RouteProblem::Overlap {
        first: first.clone(),
    })
}
