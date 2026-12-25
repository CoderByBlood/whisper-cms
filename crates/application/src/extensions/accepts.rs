//! What a theme's manifest says that it accepts of plugins (specs/026-plugin-response-proposals
//! research R10).

use domain::extension::ExtensionKind;
use domain::proposal::{AcceptanceRule, AcceptanceRules};

use crate::configuration::walk::{Leaf, Walk, take};
use crate::configuration::{Problem, ProblemCode};

/// The table.
const ACCEPTS: &str = "accepts";

/// The table for feeds, which says only what is not as for pages (specs/031-feeds research R13).
const FEEDS: &str = "accepts.feeds";

/// What the manifest that `walk` reads accepts, of an extension of `kind`, if that could be read.
/// A plugin accepts nothing and refuses nothing: it does not have the table.
pub(super) fn accepts(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
) -> Result<AcceptanceRules, Vec<Problem>> {
    let mut problems = Vec::new();
    let table = walk
        .table_at(ACCEPTS)
        .filter(|_| kind == Some(ExtensionKind::Plugin));
    problems.extend(table.map(|position| {
        Problem::new(
            ProblemCode::PluginAccepts,
            walk.file_path(),
            "a plugin says what it accepts, which only themes do",
        )
        .at(position)
        .setting(ACCEPTS)
        .help(Some("delete `[accepts]`, or make it a theme".to_owned()))
    }));
    let mut said = |table: &str, rules: &[AcceptanceRule]| -> Vec<_> {
        let rules = rules.iter().copied();
        rules
            .filter_map(|rule| {
                let leaf = walk.leaf(&format!("{table}.{}", rule.key()));
                let accepted = take(leaf.map(Leaf::boolean), &mut problems);
                Some((rule, accepted?))
            })
            .collect()
    };
    let pages = said(ACCEPTS, AcceptanceRule::ALL);
    let feeds = said(FEEDS, AcceptanceRule::FEEDS);
    let refused = pages.into_iter().filter(|(_, accepted)| !accepted);
    if problems.is_empty() {
        Ok(AcceptanceRules::refusing(refused.map(|(rule, _)| rule)).with_feeds(feeds))
    } else {
        Err(problems)
    }
}
