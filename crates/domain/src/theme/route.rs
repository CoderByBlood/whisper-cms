//! The routes of a theme, as its manifest lists them (research R2).

use std::fmt;

use super::{Matched, PageKind, RoutePattern};
use crate::address::RequestPath;
use crate::content::{TaxonomySlug, TypeSlug};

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
}

impl fmt::Display for RouteTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kind(kind) => kind.fmt(f),
            Self::Fallback => f.write_str("fallback"),
            Self::Address(pattern) => pattern.fmt(f),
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
         `listing:<type>`, `archive:<taxonomy>`, `author-archive`, `date-archive`, `not-found`, \
         `fallback`, and addresses, which begin with `/`"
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
    let kind = match text.split_once(':') {
        None => match text {
            "home" => Some(PageKind::Home),
            "post" => Some(PageKind::Post),
            "page" => Some(PageKind::Page),
            "author-archive" => Some(PageKind::AuthorArchive),
            "date-archive" => Some(PageKind::DateArchive),
            "not-found" => Some(PageKind::NotFound),
            "fallback" => return Ok(RouteTarget::Fallback),
            _ => None,
        },
        Some(("item", slug)) => declared(slug).map(PageKind::Item),
        Some(("listing", slug)) => declared(slug).map(PageKind::Listing),
        Some(("archive", slug)) => TaxonomySlug::new(slug).ok().map(PageKind::Archive),
        Some(_) => None,
    };
    kind.map(RouteTarget::Kind).ok_or(RouteProblem::Kind)
}

/// The slug of a type that a site can declare.
fn declared(slug: &str) -> Option<TypeSlug> {
    TypeSlug::new(slug).ok().filter(|slug| !slug.is_reserved())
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
    fallback: usize,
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
            .position(|route| route.target == RouteTarget::Fallback);
        match fallback {
            Some(fallback) if problems.is_empty() => Ok(Self { routes, fallback }),
            Some(_) => Err(problems),
            None => {
                problems.push(RoutesProblem {
                    at: None,
                    problem: RouteProblem::NoFallback,
                });
                Err(problems)
            }
        }
    }

    /// The routes, in the order of their numbers.
    #[must_use]
    pub fn all(&self) -> &[Route] {
        &self.routes
    }

    /// The number and the target of the route that answers pages of `kind`: its own, or the
    /// fallback.
    #[must_use]
    pub fn choose(&self, kind: &PageKind) -> (usize, &RouteTarget) {
        self.routes
            .iter()
            .map(|route| &route.target)
            .enumerate()
            .find(|(_, target)| matches!(target, RouteTarget::Kind(own) if own == kind))
            .unwrap_or((self.fallback, &RouteTarget::Fallback))
    }

    /// The number and the target of the route whose address `request` is at, if there is one, and
    /// what it matched.
    #[must_use]
    pub fn address(&self, request: &RequestPath) -> Option<(usize, &RouteTarget, Matched)> {
        self.routes
            .iter()
            .enumerate()
            .find_map(|(number, route)| match &route.target {
                RouteTarget::Address(pattern) => pattern
                    .matches(request)
                    .map(|matched| (number, &route.target, matched)),
                RouteTarget::Kind(_) | RouteTarget::Fallback => None,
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
    match (&first.target, &route.target) {
        (RouteTarget::Address(one), RouteTarget::Address(another)) if one.overlaps(another) => {
            Some(RouteProblem::Overlap {
                first: first.clone(),
            })
        }
        _ => None,
    }
}
