//! What a theme's manifest says that it accepts of plugins (specs/026-plugin-response-proposals
//! research R10).

use domain::extension::ExtensionKind;
use domain::proposal::{AcceptanceRule, AcceptanceRules};

use crate::configuration::walk::{Leaf, Walk, take};
use crate::configuration::{Problem, ProblemCode};

/// The table.
const ACCEPTS: &str = "accepts";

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
    let refused: Vec<_> = AcceptanceRule::ALL
        .iter()
        .copied()
        .filter(|rule| {
            let leaf = walk.leaf(&format!("{ACCEPTS}.{}", rule.key()));
            let accepted = take(leaf.map(Leaf::boolean), &mut problems);
            accepted == Some(false)
        })
        .collect();
    if problems.is_empty() {
        Ok(AcceptanceRules::refusing(refused))
    } else {
        Err(problems)
    }
}
