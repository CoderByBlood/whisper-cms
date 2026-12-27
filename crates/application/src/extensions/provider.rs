//! What a plugin declares about media with a service: in its manifest, and in its project, from which the manifest is
//! made (specs/037-media-references contracts/configuration.md, *A provider*).

use std::path::Path;

use domain::extension::{Capability, ExtensionKind, Requests, ShownText};
use domain::media::{
    AddressFault, AddressOf, AddressProblem, MediaProvider, ProviderValues, Widths, WrittenVariants,
};
use domain::setting::SettingName;

use super::tables::{Entries, Paired};
use crate::configuration::validate::nested;
use crate::configuration::walk::{Layer, Leaf, Walk, suggestion, take};
use crate::configuration::{Field, FieldKind, Node, Problem, ProblemCode, SourceFile, Value};

/// The settings of a plugin that provides media, the table `[media]` of a manifest. `docs/guide/extensions.md` has the
/// same table, which a test compares.
pub const MEDIA_SCHEMA: &[Field] = &[
    Field {
        name: "description",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "What it provides, for owners, on one line of at most 500 characters.",
    },
    Field {
        name: "address",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The address of a medium, with `{name}` for its name.",
    },
    Field {
        name: "variants.widths",
        kind: FieldKind::IntegerArray,
        required: false,
        default: None,
        summary: "The widths in pixels that it has pictures in: 1 to 10 whole numbers from 16 to 8192, rising. Needed with `variants.address`.",
    },
    Field {
        name: "variants.address",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The address of a picture in one of these widths, with `{name}` and `{width}`. Needed with `variants.widths`.",
    },
    Field {
        name: "local.address",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The address of a picture of the site in one of these widths, with `{address}` for its whole address, and `{width}`. Needs `variants`.",
    },
    Field {
        name: "values",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "What a site has to say, such as the name of its account, each a `[media.values.<value>]` table with a `description`; at most 10. Addresses have it as `{<value>}`.",
    },
];

/// The settings of a value.
const VALUE_SCHEMA: &[Field] = &[Field {
    name: "description",
    kind: FieldKind::String,
    required: true,
    default: None,
    summary: "What it is, for owners, on one line of at most 500 characters.",
}];

const VALUES: Entries = Entries {
    schema: VALUE_SCHEMA,
    code: ProblemCode::InvalidValue,
    needs: "`description`",
    help: "write the value as in `[media.values.account]`, with `description = \"The name of your account\"`",
};

const PAIRED: Paired = Paired {
    capability: Capability::ServeMedia,
    table: "media",
    one: "address",
    many: "media",
    example: "write `description` and `address` in `[media]`",
    code: ProblemCode::InvalidValue,
};

/// The help of a problem that has none of its own.
const HELP: &str = "a provider has a `description` and an `address`, such as \
                    `https://media.example/{name}` (docs/guide/media.md#write-a-provider)";

/// How the plugin whose manifest `walk` reads provides media, if it does and this could be read. The extension is of
/// `kind` and requests `requests`.
pub(super) fn media(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<MediaProvider> {
    let leaf = walk.leaf("media");
    let of_theme = leaf.filter(|_| kind == Some(ExtensionKind::Theme));
    problems.extend(of_theme.map(|leaf| {
        let message = "a theme has `[media]`, which only plugins have".to_owned();
        let help = "delete `[media]`, or make it a plugin".to_owned();
        VALUES.problem(leaf, message, Some(help))
    }));
    problems.extend(requests.and_then(|requests| PAIRED.unmatched(walk, requests, leaf.is_none())));
    take(leaf.map(read), problems)
}

/// What a project declares about media in `node`, which `file` has as `setting`.
///
/// # Errors
///
/// Every problem, as a manifest with this declaration has it.
pub fn media_declaration(
    file: &Path,
    setting: &str,
    node: &Node,
) -> Result<MediaProvider, Vec<Problem>> {
    read(&Leaf {
        file,
        field: MANIFEST_FIELD,
        setting: setting.to_owned(),
        node,
        layer: Layer::Manifest,
    })
}

/// What a project's declaration is read as: the table `media` of a manifest.
const MANIFEST_FIELD: &Field = &Field {
    name: "media",
    kind: FieldKind::Table,
    required: false,
    default: None,
    summary: "",
};

/// The provider in the table `leaf`.
fn read(leaf: &Leaf<'_>) -> Result<MediaProvider, Vec<Problem>> {
    leaf.table()?;
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: leaf.node.clone(),
    };
    let walk = Walk::new(&file, MEDIA_SCHEMA, leaf.layer, &[]);
    let mut problems = walk.problems.clone();
    let provider = provider(&walk, &mut problems);
    let position = leaf.node.position;
    let problems = problems.iter();
    let problems: Vec<_> = problems
        .map(|problem| nested(problem, &leaf.setting, position, HELP))
        .collect();
    provider.filter(|_| problems.is_empty()).ok_or(problems)
}

/// The provider whose settings `walk` has.
fn provider(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<MediaProvider> {
    let description = walk.leaf("description").map(description);
    let description = take(description, problems);
    let values = walk.leaf("values").map(values);
    // What is wrong with a value would be told again as a place that is not declared.
    let sound = values.as_ref().is_none_or(Result::is_ok);
    let values = take(values, problems).unwrap_or_default();
    let widths = take(walk.leaf("variants.widths").map(widths), problems);
    let mut text = |name| {
        take(
            walk.leaf(name).map(|leaf| leaf.string().map(str::to_owned)),
            problems,
        )
    };
    let address = text("address");
    let variant = text("variants.address");
    let local = text("local.address");
    problems.extend(lacking(walk));
    let variants = widths.zip(variant.as_deref());
    let variants = variants.map(|(widths, address)| WrittenVariants {
        widths,
        address,
        local: local.as_deref(),
    });
    let names: Vec<_> = values.iter().map(|(name, _)| name.to_string()).collect();
    let made = MediaProvider::new(description?, values, address.as_deref()?, variants);
    let made = made.map_err(|wrong| {
        let wrong = wrong.iter().filter(|_| sound);
        let told = wrong.filter_map(|(of, problem)| in_address(walk, *of, problem, &names));
        told.collect()
    });
    take(Some(made), problems)
}

/// The text of the description at `leaf`.
fn description(leaf: &Leaf<'_>) -> Result<ShownText, Vec<Problem>> {
    let text = leaf.string()?;
    leaf.check(ShownText::new(text, ShownText::DESCRIPTION))
}

/// The values that the table `leaf` declares.
fn values(leaf: &Leaf<'_>) -> Result<ProviderValues, Vec<Problem>> {
    let found = VALUES.read(leaf, None, |setting, key, walk, problems| {
        let name = SettingName::new(&key.name);
        let name = VALUES.name(leaf, setting, key, name, problems);
        let about = take(walk.leaf("description").map(description), problems);
        name.zip(about)
    })?;
    leaf.check(ProviderValues::new(found))
}

/// The widths at `leaf`.
fn widths(leaf: &Leaf<'_>) -> Result<Widths, Vec<Problem>> {
    let numbers = match &leaf.node.value {
        Value::Array(all) => all.iter().map(|one| match one.value {
            Value::Integer(number) => Some(number),
            _ => None,
        }),
        other => return Err(vec![leaf.wrong_type(other)]),
    };
    // What is no number breaks the same rule as a wrong one.
    let numbers: Vec<_> = numbers.map(Option::unwrap_or_default).collect();
    leaf.check(Widths::new(&numbers))
}

/// The problem of each setting about variants without another that it needs.
fn lacking(walk: &Walk<'_>) -> Vec<Problem> {
    let (widths, address) = ("variants.widths", "variants.address");
    let needs = [
        (widths, address),
        (address, widths),
        ("local.address", widths),
    ];
    let lacking = needs.into_iter().filter_map(|(has, needs)| {
        let leaf = walk.leaf(has).filter(|_| walk.leaf(needs).is_none())?;
        let message = format!("`{has}` needs `media.{needs}` too");
        let problem = Problem::new(ProblemCode::MissingSetting, leaf.file, message);
        Some(problem.at(leaf.node.position).setting(has))
    });
    lacking.collect()
}

/// The mistake `found` in the address `of` of the provider that `walk` reads, which declares the values `names`.
fn in_address(
    walk: &Walk<'_>,
    of: AddressOf,
    found: &AddressProblem,
    names: &[String],
) -> Option<Problem> {
    let leaf = walk.leaf(match of {
        AddressOf::Medium => "address",
        AddressOf::Variant => "variants.address",
        AddressOf::Local => "local.address",
    });
    leaf.map(|leaf| at_address(leaf, of, found, names))
}

/// The mistake `found` in the address `of`, which `leaf` has.
fn at_address(leaf: &Leaf<'_>, of: AddressOf, found: &AddressProblem, names: &[String]) -> Problem {
    let setting = &leaf.setting;
    let AddressProblem { column, fault } = found;
    let message = format!("`{setting}`, character {column}: {fault}");
    let help = match fault {
        AddressFault::Unknown(name) => {
            let mut known: Vec<&str> = of.names().collect();
            known.extend(names.iter().map(String::as_str));
            let near = suggestion(name, known.iter().copied());
            let near = near.map(|near| format!("did you mean `{{{near}}}`?"));
            near.or_else(|| Some(format!("declare it in `[media.values.{name}]`")))
        }
        _ => None,
    };
    let problem = Problem::new(ProblemCode::MediaAddress, leaf.file, message);
    problem.at(leaf.node.position).setting(setting).help(help)
}
