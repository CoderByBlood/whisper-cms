//! What an extension says that crawlers may not read: in its manifest, and in its project, from which the manifest is
//! made (specs/038-sitemaps-discovery contracts/configuration.md, *The manifest, and the project it is made from*).

use std::path::Path;

use domain::configuration::CrawlerRules;
use domain::extension::{Capability, ExtensionKind, Requests};

use super::parent::is_child;
use crate::configuration::robots::declared_rules;
use crate::configuration::walk::{Layer, Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Node, Problem, ProblemCode};

/// The table.
const TABLE: &str = "discovery";

/// What the extension whose manifest `walk` reads says, if it says something and this could be read. It requests
/// `requests`.
pub(super) fn crawlers(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<CrawlerRules> {
    let leaf = walk.leaf(TABLE)?;
    let capability = Capability::GuideCrawlers;
    let missing = requests.is_some_and(|requests| !requests.contains_key(&capability));
    // A child theme can have neither, which is told elsewhere.
    let missing = missing && !is_child(walk, kind);
    problems.extend(missing.then(|| {
        let message = format!(
            "the manifest says in `[{TABLE}]` what crawlers may not read, which needs the capability `{capability}`, \
             and does not request it"
        );
        let help = format!(
            "add this to extension.toml:\n\n[capabilities.{capability}]\nneed = \"required\""
        );
        Problem::new(ProblemCode::CapabilityNotRequested, leaf.file, message)
            .at(leaf.node.position)
            .setting(TABLE)
            .help(Some(help))
    }));
    take(Some(declared_rules(leaf)), problems)
}

/// What a project says in `node`, which `file` has as `setting`.
///
/// # Errors
///
/// Every problem, as a manifest with this table has it.
pub fn crawler_declaration(
    file: &Path,
    setting: &str,
    node: &Node,
) -> Result<CrawlerRules, Vec<Problem>> {
    declared_rules(&Leaf {
        file,
        field: MANIFEST_FIELD,
        setting: setting.to_owned(),
        node,
        layer: Layer::Manifest,
    })
}

/// What a project's table is read as: the table `discovery` of a manifest.
const MANIFEST_FIELD: &Field = &Field {
    name: TABLE,
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "",
};
