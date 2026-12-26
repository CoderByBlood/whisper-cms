//! What a plugin declares about its components: in its manifest, and in its project, from which the manifest is
//! made (specs/036-content-components contracts/configuration.md, *`extension.toml` of a plugin*).

use std::path::Path;

use domain::component::{
    Component, ComponentName, ComponentTag, FormProblem, OfferedComponents, Unfit,
};
use domain::extension::{ExtensionKind, ShownText};
use domain::policy::ExtensionId;

use super::settings::declared::{Dates, values};
use super::tables::Entries;
use crate::configuration::fields::strings;
use crate::configuration::walk::{Layer, Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Node, Problem, ProblemCode, Value};

/// The settings of a component, a `[components.<component>]` table of a manifest. `docs/guide/extensions.md` has
/// the same table, which a test compares.
pub const COMPONENT_SCHEMA: &[Field] = &[
    Field {
        name: "description",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What it is, for authors, on one line of at most 500 characters.",
    },
    Field {
        name: "form",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "Its [plain form](components.md#the-plain-form), of at most 4 KiB.",
    },
    Field {
        name: "inside",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether something stands between its tags.",
    },
    Field {
        name: "inline",
        kind: FieldKind::Boolean,
        required: false,
        default: Some("false"),
        summary: "Whether it stands in a sentence. Any other stands on its own.",
    },
    Field {
        name: "values",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "The values that authors give it, each a `[components.<component>.values.<value>]` table.",
    },
];

const COMPONENTS: Entries = Entries {
    schema: COMPONENT_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`description` and `form`",
    help: "write the component as in `[components.notice]`, with `description = \"A notice\"` and \
           `form = \"<div>{{ inside }}</div>\"` (docs/guide/components.md)",
};

/// The help of a mistake in a form.
const FORM_HELP: &str =
    "correct the form; its rules are in docs/guide/components.md#the-plain-form";

/// The components that the manifest that `walk` reads declares, of the extension `id` of `kind`, if these could be
/// read.
pub(super) fn components(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    id: Option<&ExtensionId>,
    problems: &mut Vec<Problem>,
) -> Option<OfferedComponents> {
    let leaf = walk.leaf("components")?;
    take(Some(read(leaf, kind, id, Dates::OfToml)), problems)
}

/// The components that a project declares in `node`, which `file` has as `setting`. JSON has no dates, so each is a
/// text there, and no text of several lines, so a form may be a list of its lines.
///
/// # Errors
///
/// Every problem, as a manifest with these declarations has it.
pub fn component_declarations(
    file: &Path,
    setting: &str,
    node: &Node,
) -> Result<OfferedComponents, Vec<Problem>> {
    let leaf = Leaf {
        file,
        field: MANIFEST_FIELD,
        setting: setting.to_owned(),
        node,
        layer: Layer::Manifest,
    };
    read(&leaf, None, None, Dates::OfText)
}

/// What a project's declarations are read as: the table `components` of a manifest.
const MANIFEST_FIELD: &Field = &Field {
    name: "components",
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "",
};

/// The components in the table `leaf`.
fn read(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    id: Option<&ExtensionId>,
    dates: Dates,
) -> Result<OfferedComponents, Vec<Problem>> {
    let found = COMPONENTS.read(leaf, kind, |setting, key, walk, problems| {
        let name = ComponentName::new(&key.name);
        let name = name.and_then(|name| match id {
            Some(id) => ComponentTag::of(id, &name).map(|_| name),
            None => Ok(name),
        });
        let name = COMPONENTS.name(leaf, setting, key, name, problems);
        let component = component(walk, name?, dates, problems)?;
        Some((component.name().clone(), component))
    })?;
    leaf.check(OfferedComponents::new(found.into_values().collect()))
}

/// The component `name` that `walk` reads.
fn component(
    walk: &Walk<'_>,
    name: ComponentName,
    dates: Dates,
    problems: &mut Vec<Problem>,
) -> Option<Component> {
    let description = walk.leaf("description").map(|leaf| {
        let text = leaf.string()?;
        leaf.check(ShownText::new(text, ShownText::DESCRIPTION))
    });
    let description = take(description, problems);
    let mut flag = |name: &str| {
        let flag = take(walk.leaf(name).map(Leaf::boolean), problems);
        flag.unwrap_or_default()
    };
    let stands = (flag("inside"), flag("inline"));
    let given = walk.leaf("values").map(|leaf| values(leaf, dates));
    let given = take(given, problems);
    let leaf = walk.leaf("form")?;
    let form = take(Some(form(leaf, dates)), problems)?;
    // What is wrong with the values would be told again as something that the form does not have.
    let description = description.filter(|_| problems.is_empty())?;
    let made = Component::new(name, description, given.unwrap_or_default(), stands, &form);
    let made = made.map_err(|unfit| match unfit {
        Unfit::Invalid(error) => {
            let of = walk.leaf("values").unwrap_or(leaf);
            vec![of.problem(&error)]
        }
        Unfit::Form(problems) => problems.iter().map(|one| in_form(leaf, one)).collect(),
    });
    take(Some(made), problems)
}

/// The text of the form at `leaf`.
fn form(leaf: &Leaf<'_>, dates: Dates) -> Result<String, Vec<Problem>> {
    match &leaf.node.value {
        Value::Array(_) if dates == Dates::OfText => strings(leaf).map(|lines| lines.join("\n")),
        _ => leaf.string().map(str::to_owned),
    }
}

/// The mistake `found` in the form at `leaf`.
fn in_form(leaf: &Leaf<'_>, found: &FormProblem) -> Problem {
    let setting = &leaf.setting;
    let FormProblem {
        line,
        column,
        fault,
    } = found;
    let message = format!("`{setting}`, line {line}, column {column}: {fault}");
    Problem::new(ProblemCode::ComponentForm, leaf.file, message)
        .at(leaf.node.position)
        .setting(setting)
        .help(Some(FORM_HELP.to_owned()))
}
