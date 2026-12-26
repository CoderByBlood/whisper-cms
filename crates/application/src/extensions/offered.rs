//! What a theme's manifest says about its templates (specs/032-default-theme
//! contracts/configuration.md), and what a plugin's says about its widgets.

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::extension::{Capability, ExtensionKind, Requests, ShownText, Templates};
use domain::menu::LocationName;
use domain::template::TemplateName;
use domain::theme::{Locations, Offer, OfferedFor, Offers};
use domain::widget::{OfferedWidgets, WidgetName};

use super::tables::Entries;
use crate::configuration::walk::{Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Problem, ProblemCode, Value};

/// The table.
const TEMPLATES: &str = "templates";

/// The settings of a template that a theme offers to authors, a `[templates.offers.<template>]` table of
/// its manifest.
pub const OFFER_SCHEMA: &[Field] = &[
    Field {
        name: "name",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What authors see, on one line of at most 200 characters.",
    },
    Field {
        name: "kinds",
        kind: FieldKind::StringArray,
        required: true,
        default: None,
        summary: "What it is for: `post`, `page`, `item` for every declared type, or one as `item:recipes`.",
    },
];

const ENTRIES: Entries = Entries {
    schema: OFFER_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`name` and `kinds`",
    help: "write the template as in `[templates.offers.landing]`, with `name = \"Landing page\"` and \
           `kinds = [\"page\"]`",
};

/// The settings of a place where a theme can show a menu, a `[templates.locations.<location>]` table of
/// its manifest (specs/034-navigation-menus contracts/configuration.md).
pub const LOCATION_SCHEMA: &[Field] = &[Field {
    name: "description",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "What the place is for, on one line of at most 500 characters.",
}];

const LOCATIONS: Entries = Entries {
    schema: LOCATION_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`description`",
    help: "write the place as in `[templates.locations.primary]`, with \
           `description = \"In the header of every page\"`",
};

/// The settings of a place where a theme can show widgets, a `[templates.regions.<region>]` table of its
/// manifest (specs/035-theme-regions-widgets contracts/configuration.md).
pub const REGION_SCHEMA: &[Field] = LOCATION_SCHEMA;

const REGIONS: Entries = Entries {
    schema: REGION_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`description`",
    help: "write the place as in `[templates.regions.sidebar]`, with \
           `description = \"Beside the content of every page\"`",
};

/// The settings of a widget that a plugin offers, a `[widgets.<widget>]` table of its manifest
/// (specs/035-theme-regions-widgets contracts/configuration.md).
pub const WIDGET_SCHEMA: &[Field] = &[Field {
    name: "description",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "What owners get when they place it, on one line of at most 500 characters.",
}];

const WIDGETS: Entries = Entries {
    schema: WIDGET_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`description`",
    help: "write the widget as in `[widgets.offers]`, with `description = \"The offers of the week\"`",
};

/// What the manifest that `walk` reads says about templates, of an extension of `kind`, if that could be
/// read. A plugin has none, and says nothing.
pub(super) fn templates(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
) -> Result<Templates, Vec<Problem>> {
    let mut problems = Vec::new();
    let table = walk.table_at(TEMPLATES);
    let table = table.filter(|_| kind == Some(ExtensionKind::Plugin));
    problems.extend(table.map(|position| {
        let message = "a plugin says something about templates, which only themes have";
        Problem::new(ProblemCode::PluginTemplates, walk.file_path(), message)
            .at(position)
            .setting(TEMPLATES)
            .help(Some("delete `[templates]`, or make it a theme".to_owned()))
    }));
    let hierarchy = walk.leaf("templates.hierarchy").map(Leaf::boolean);
    let hierarchy = take(hierarchy, &mut problems).unwrap_or_default();
    let offers = walk.leaf("templates.offers").map(offers);
    let offers = take(offers, &mut problems).unwrap_or_default();
    let locations = walk.leaf("templates.locations");
    let locations = locations.map(|leaf| places(&LOCATIONS, leaf));
    let locations = take(locations, &mut problems).unwrap_or_default();
    let regions = walk.leaf("templates.regions");
    let regions = regions.map(|leaf| places(&REGIONS, leaf));
    let regions = take(regions, &mut problems).unwrap_or_default();
    if problems.is_empty() {
        Ok(Templates {
            hierarchy,
            offers,
            locations,
            regions,
        })
    } else {
        Err(problems)
    }
}

/// The offers in the table `leaf`.
fn offers(leaf: &Leaf<'_>) -> Result<Offers, Vec<Problem>> {
    let found = ENTRIES.read(leaf, None, |setting, key, walk, problems| {
        let template = TemplateName::new(&key.name);
        let template = ENTRIES.name(leaf, setting, key, template, problems);
        let name = walk.leaf("name").map(|leaf| {
            let text = leaf.string()?;
            leaf.check(ShownText::new(text, ShownText::NAME))
        });
        let name = take(name, problems);
        let kinds = walk.leaf("kinds").map(|leaf| {
            let kinds = kinds(leaf)?;
            Ok((leaf, kinds))
        });
        let offer = name.zip(take(kinds, problems));
        let offer = offer.and_then(|(name, (leaf, kinds))| {
            take(Some(leaf.check(Offer::new(name, kinds))), problems)
        });
        template.zip(offer)
    })?;
    leaf.check(Offers::new(found))
}

/// The locations or regions in the table `leaf`, which `entries` describes.
fn places(entries: &Entries, leaf: &Leaf<'_>) -> Result<Locations, Vec<Problem>> {
    let found = described(entries, leaf, None, LocationName::new)?;
    leaf.check(Locations::new(found))
}

/// The description of each entry of the table `leaf`, which `entries` describes and whose names `named` reads, of an
/// extension of `kind` if only a plugin has the table.
fn described<N: Ord>(
    entries: &Entries,
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    named: fn(&str) -> Result<N, InvalidValue>,
) -> Result<BTreeMap<N, ShownText>, Vec<Problem>> {
    entries.read(leaf, kind, |setting, key, walk, problems| {
        let name = entries.name(leaf, setting, key, named(&key.name), problems);
        let text = walk.leaf("description").map(|leaf| {
            let text = leaf.string()?;
            leaf.check(ShownText::new(text, ShownText::DESCRIPTION))
        });
        name.zip(take(text, problems))
    })
}

/// The widgets that the manifest that `walk` reads offers, of an extension of `kind` that requests `requests`,
/// if these could be read. Without the right to propose, it could give none of them.
pub(super) fn widgets(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<OfferedWidgets> {
    let leaf = walk.leaf("widgets")?;
    let found = described(&WIDGETS, leaf, kind, WidgetName::new);
    let found = found.and_then(|found| leaf.check(OfferedWidgets::new(found)));
    let found = take(Some(found), problems)?;
    let right = Capability::ProposeResponses;
    let lacks = requests.is_some_and(|requests| !requests.contains_key(&right));
    problems.extend((lacks && !found.all().is_empty()).then(|| {
        let message = format!(
            "the manifest offers widgets in `[widgets]`, which needs the capability `{right}`, and does not \
             request it"
        );
        let help = format!(
            "add this to extension.toml:\n\n[capabilities.{right}]\nneed = \"required\""
        );
        WIDGETS.problem(leaf, message, Some(help))
    }));
    Some(found)
}

/// What the list `leaf` names.
fn kinds(leaf: &Leaf<'_>) -> Result<Vec<OfferedFor>, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let (mut kinds, mut problems) = (Vec::new(), Vec::new());
    for element in elements {
        let found = match &element.value {
            Value::String(text) => OfferedFor::parse(text).map_err(|error| leaf.problem(&error)),
            other => Err(leaf.wrong_type(other)),
        };
        match found {
            Ok(kind) => kinds.push(kind),
            Err(problem) => problems.push(problem.at(element.position)),
        }
    }
    if problems.is_empty() {
        Ok(kinds)
    } else {
        Err(problems)
    }
}
