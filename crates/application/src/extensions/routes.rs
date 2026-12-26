//! The routes that a theme's manifest lists (specs/025-theme-runtime research R2).

use domain::extension::ExtensionKind;
use domain::theme::{Route, RouteProblem, Routes};

use super::parent::is_child;
use crate::configuration::walk::{Leaf, Walk, shown};
use crate::configuration::{Position, Problem, ProblemCode, Value};

/// The setting.
const ROUTES: &str = "routes";

/// The routes of the manifest that `walk` reads, of an extension of `kind`, if that could be read:
/// a theme has some, unless it is a child, and a plugin none.
pub(super) fn routes(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
) -> Result<Option<Routes>, Vec<Problem>> {
    match (walk.leaf(ROUTES), kind) {
        (Some(leaf), Some(ExtensionKind::Plugin)) => Err(vec![
            Problem::new(
                ProblemCode::PluginRoutes,
                leaf.file,
                "a plugin has routes, which only themes have",
            )
            .at(leaf.node.position)
            .setting(ROUTES)
            .help(Some("delete `routes`, or make it a theme".to_owned())),
        ]),
        (Some(leaf), _) => listed(leaf).map(Some),
        (None, Some(ExtensionKind::Theme)) if !is_child(walk, kind) => {
            // A kind that could be read has its place.
            let kind = walk.leaf("kind").map(|leaf| (leaf, leaf.node.position));
            let missing = |(leaf, at)| problem(leaf, at, None, &RouteProblem::NoFallback);
            Err(kind.map(missing).into_iter().collect())
        }
        (None, _) => Ok(None),
    }
}

/// The routes in the list `leaf`, or everything that is wrong with them.
fn listed(leaf: &Leaf<'_>) -> Result<Routes, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let mut problems = Vec::new();
    let mut routes = Vec::new();
    let mut places = Vec::new();
    for element in elements {
        let Value::String(text) = &element.value else {
            problems.push(leaf.wrong_type(&element.value).at(element.position));
            continue;
        };
        match Route::parse(text) {
            Ok(route) => {
                routes.push(route);
                places.push((element.position, text.as_str()));
            }
            Err(error) => problems.push(problem(leaf, element.position, Some(text), &error)),
        }
    }
    // One that cannot be read may be the fallback.
    let whole = problems.is_empty();
    match Routes::new(routes) {
        Ok(routes) if whole => Ok(routes),
        Ok(_) => Err(problems),
        Err(found) => {
            let found = found
                .into_iter()
                .filter(|found| whole || found.problem != RouteProblem::NoFallback);
            problems.extend(found.map(|found| {
                let place = found.at.and_then(|at| places.get(at)).copied();
                let (at, text) =
                    place.map_or((leaf.node.position, None), |(at, text)| (at, Some(text)));
                problem(leaf, at, text, &found.problem)
            }));
            Err(problems)
        }
    }
}

/// The problem `error` of the route `text`, or of all routes, at `position` of the file of `leaf`.
fn problem(
    leaf: &Leaf<'_>,
    position: Position,
    text: Option<&str>,
    error: &RouteProblem,
) -> Problem {
    let (code, help) = match error {
        RouteProblem::Syntax { .. } => (
            ProblemCode::RouteSyntax,
            "write it as `GET post`, or as `GET /projects/{name}/`",
        ),
        RouteProblem::Method => (
            ProblemCode::RouteMethod,
            "write `GET`, which also answers `HEAD`; the host answers every other method",
        ),
        RouteProblem::Kind => (
            ProblemCode::RouteKind,
            "correct its name; docs/guide/themes.md lists the page kinds",
        ),
        RouteProblem::Reserved => (
            ProblemCode::RouteReserved,
            "choose an address with another beginning",
        ),
        RouteProblem::Twice { .. } => (ProblemCode::RouteTwice, "delete one of them"),
        RouteProblem::Overlap { .. } => (
            ProblemCode::RouteOverlap,
            "change one of them so that no address is that of both",
        ),
        RouteProblem::TooMany => (
            ProblemCode::RouteTooMany,
            "answer several addresses with one route that has names, such as `GET /projects/{name}/`",
        ),
        RouteProblem::NoFallback => (
            ProblemCode::RouteFallback,
            "add `\"GET fallback\"` to `routes` in extension.toml, and a handler for it",
        ),
    };
    let message = text.map_or_else(
        || error.to_string(),
        |text| format!("the route `{}` is refused: {error}", shown(text)),
    );
    Problem::new(code, leaf.file, message)
        .at(position)
        .setting(ROUTES)
        .help(Some(help.to_owned()))
}
