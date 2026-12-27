//! The settings of the search: `site.language` and the `[search]` table
//! (specs/030-site-search contracts/configuration.md).

use std::collections::BTreeSet;

use domain::address::{Permalinks, Segment};
use domain::configuration::InvalidValue;
use domain::content::{ContentKind, ContentTypes};
use domain::search::Language;

use super::permalinks::base_of;
use super::walk::{Leaf, Walk, shown, take};
use super::{Problem, Value};

/// The help of a language that is refused.
const LANGUAGE_HELP: &str = "write the language's code, such as `en` or `pt-BR`";

/// The language `walk` names, if any; its problem goes into `problems`.
pub(super) fn site_language(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Language> {
    take(
        walk.leaf("site.language").map(|leaf| {
            leaf.string().and_then(|text| {
                Language::new(text).map_err(|error| {
                    vec![leaf.problem(&error).help(Some(LANGUAGE_HELP.to_owned()))]
                })
            })
        }),
        problems,
    )
}

/// The segment of the search page that `walk` gives, or none when searching is off; a problem of
/// either setting goes into `problems`.
pub(super) fn search_base(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Segment> {
    let enabled = take(
        Some(walk.leaf("search.enabled").map_or(Ok(true), Leaf::boolean)),
        problems,
    );
    let base = take(
        Some(walk.leaf("search.base").map(base_of).transpose()),
        problems,
    );
    base.flatten()
        .or_else(|| Permalinks::default().search)
        .filter(|_| enabled != Some(false))
}

/// The kinds of `types` that `setting` leaves out; the problems of the others go into
/// `problems`. `types` is `None` when the types have problems of their own.
pub(super) fn left_out(
    walk: &Walk<'_>,
    setting: &str,
    types: Option<&ContentTypes>,
    problems: &mut Vec<Problem>,
) -> BTreeSet<ContentKind> {
    let Some(leaf) = walk.leaf(setting) else {
        return BTreeSet::new();
    };
    let Value::Array(entries) = &leaf.node.value else {
        problems.push(leaf.wrong_type(&leaf.node.value));
        return BTreeSet::new();
    };
    let mut kinds = BTreeSet::new();
    for entry in entries {
        let Value::String(name) = &entry.value else {
            problems.push(leaf.wrong_type(&entry.value).at(entry.position));
            continue;
        };
        let kind = types.map(|types| (types, types.kind_of(name)));
        match kind {
            Some((_, Some(kind))) => {
                kinds.insert(kind);
            }
            Some((types, None)) => {
                let known: Vec<String> = types
                    .kinds()
                    .map(|kind| format!("`{}`", kind.folder()))
                    .collect();
                let help = format!(
                    "use {}, or declare the type in `[types.{}]`",
                    known.join(", "),
                    shown(name)
                );
                let problem = leaf.problem(&InvalidValue::UnknownKind);
                problems.push(problem.at(entry.position).help(Some(help)));
            }
            None => {}
        }
    }
    kinds
}
