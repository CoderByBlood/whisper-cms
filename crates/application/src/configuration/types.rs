//! The content types a site declares in `site.toml`, each a `[types.<slug>]` table
//! (specs/013-custom-content-types research R1).

use domain::configuration::InvalidValue;
use std::path::Path;

use domain::address::{Segment, Structure};
use domain::content::{ContentKind, ContentType, ContentTypes, TermName, TypeSlug};

use super::permalinks::{base_of, structure_of};
use super::validate::{code_of, nested, not_a_table};
use super::walk::{Leaf, Walk, shown, take};
use super::{Key, Node, Problem, ProblemCode, SourceFile, TYPE_SCHEMA, Value};

/// The help of a problem inside a type's table that has none of its own.
const TYPE_HELP: &str =
    "a type has a `name`, and optionally `hierarchical`, `base`, and for a dated type `permalink`";

/// The content types `walk` declares, none of them named after one of `taxonomies`, the names
/// of the site's taxonomies; their problems go into `problems`.
pub(super) fn site_types(
    walk: &Walk<'_>,
    taxonomies: &[String],
    problems: &mut Vec<Problem>,
) -> Option<ContentTypes> {
    match walk.leaf("types") {
        None => Some(ContentTypes::default()),
        Some(leaf) => take(
            Some(
                leaf.table()
                    .and_then(|entries| declared_types(leaf, entries, taxonomies))
                    .and_then(|declared| leaf.check(ContentTypes::new(declared))),
            ),
            problems,
        ),
    }
}

/// The names the `types` table of `walk` gives, valid or not, so that a taxonomy naming one of
/// them is left to the type's own problems.
pub(super) fn type_names(walk: &Walk<'_>) -> Vec<String> {
    keys_of(walk, "types")
}

/// The keys of the table `name` of `walk`, none when it is missing or not a table.
pub(super) fn keys_of(walk: &Walk<'_>, name: &str) -> Vec<String> {
    walk.leaf(name)
        .and_then(|leaf| leaf.table().ok())
        .map_or_else(Vec::new, |entries| {
            entries.iter().map(|(key, _)| key.name.clone()).collect()
        })
}

/// Checks each entry of the `types` table.
fn declared_types(
    leaf: &Leaf<'_>,
    entries: &[(Key, Node)],
    taxonomies: &[String],
) -> Result<Vec<ContentType>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut declared = Vec::new();
    for (key, node) in entries {
        match declared_type(leaf, key, node, taxonomies) {
            Ok(content_type) => declared.push(content_type),
            Err(found) => problems.extend(found),
        }
    }
    if problems.is_empty() {
        Ok(declared)
    } else {
        Err(problems)
    }
}

/// The slug of the type `key` declares, at `setting`: not a folder of `content/` already, nor
/// one of `taxonomies`.
fn type_slug(
    leaf: &Leaf<'_>,
    key: &Key,
    setting: &str,
    taxonomies: &[String],
) -> Result<TypeSlug, Vec<Problem>> {
    let at_key = |error: &InvalidValue, help: String| {
        vec![
            Problem::new(code_of(error), leaf.file, format!("`{setting}` {error}"))
                .at(key.position)
                .setting(setting)
                .help(Some(help)),
        ]
    };
    TypeSlug::new(&key.name)
        .map_err(|error| {
            let lower = key.name.to_lowercase();
            let rule = "lowercase ASCII letters, digits, and `-`, at most 32 characters";
            let help = TypeSlug::new(&lower).map_or_else(
                |_| format!("use a slug of {rule}"),
                |_| format!("use `{lower}`, a slug of {rule}"),
            );
            let message = format!("the type name `{}` {error}", shown(&key.name));
            vec![
                Problem::new(code_of(&error), leaf.file, message)
                    .at(key.position)
                    .setting(setting)
                    .help(Some(help)),
            ]
        })
        .and_then(|slug| {
            let taxonomy = taxonomies.iter().any(|name| name == slug.as_str());
            let why = if taxonomy {
                "a taxonomy has it, and its terms would share the folder"
            } else {
                "`posts`, `pages`, `taxonomies`, and `patterns` are folders of `content/` already"
            };
            let error = InvalidValue::ReservedType {
                slug: slug.to_string(),
            };
            let help = format!("{why}; give the type another name");
            if slug.is_reserved() || taxonomy {
                Err(at_key(&error, help))
            } else {
                Ok(slug)
            }
        })
}

/// Checks the type `key` declares: its slug, then its settings.
fn declared_type(
    leaf: &Leaf<'_>,
    key: &Key,
    node: &Node,
    taxonomies: &[String],
) -> Result<ContentType, Vec<Problem>> {
    let setting = format!("types.{}", shown(&key.name));
    let slug = type_slug(leaf, key, &setting, taxonomies);
    if !matches!(node.value, Value::Table(_)) {
        let mut problems = slug.err().unwrap_or_default();
        problems.push(not_a_table(leaf, node, &setting, "`name`"));
        return Err(problems);
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, TYPE_SCHEMA, leaf.layer, &[]);
    let mut problems: Vec<Problem> = walk
        .problems
        .iter()
        .map(|problem| nested(problem, &setting, key.position, TYPE_HELP))
        .collect();
    let leaf_of = |name: &str| {
        walk.leaf(name).map(|found| Leaf {
            file: leaf.file,
            field: found.field,
            setting: format!("{setting}.{name}"),
            node: found.node,
            layer: found.layer,
        })
    };
    let name = take(
        leaf_of("name").as_ref().map(|l| {
            l.string().and_then(|s| {
                TermName::new(s).map_err(|error| {
                    let help = "give a name of 1–200 characters on one line";
                    vec![l.problem(&error).help(Some(help.to_owned()))]
                })
            })
        }),
        &mut problems,
    );
    let hierarchical =
        take(
            Some(
                leaf_of("hierarchical")
                    .as_ref()
                    .map_or(Ok(false), |l| match l.node.value {
                        Value::Boolean(value) => Ok(value),
                        ref other => Err(vec![l.wrong_type(other).help(Some(
                        "write `true` for items with parents, as pages, or `false` for dated \
                         items, as posts"
                            .to_owned(),
                    ))]),
                    }),
            ),
            &mut problems,
        );
    let base_leaf = leaf_of("base");
    let base = take(
        Some(base_leaf.as_ref().map(base_of).transpose()),
        &mut problems,
    );
    let permalink_leaf = leaf_of("permalink");
    let permalink = take(
        Some(permalink_leaf.as_ref().map(structure_of).transpose()),
        &mut problems,
    );
    problems.extend(slug.as_ref().err().into_iter().flatten().cloned());
    match (slug, name, hierarchical, base, permalink) {
        (Ok(slug), Some(name), Some(hierarchical), Some(base), Some(permalink))
            if problems.is_empty() =>
        {
            addressed(
                ContentType::new(ContentKind::Custom(slug), name, hierarchical),
                (leaf.file, key, &setting),
                (base, permalink),
                permalink_leaf.as_ref(),
            )
        }
        _ => Err(problems),
    }
}

/// `declared`, declared by `key` in `file` at `setting`, with its `base` and `permalink`: a type
/// needs a base when its slug cannot be one, and only a dated type has a structure, without
/// `{category}`.
fn addressed(
    declared: ContentType,
    (file, key, setting): (&Path, &Key, &str),
    (base, permalink): (Option<Segment>, Option<Structure>),
    permalink_leaf: Option<&Leaf<'_>>,
) -> Result<ContentType, Vec<Problem>> {
    let slug = declared.kind().folder().to_owned();
    if let (None, Err(error)) = (&base, Segment::new(&slug)) {
        let message = format!("`{setting}` needs a `base`: its slug `{slug}` {error}");
        let help = "give the type a `base` of lowercase ASCII letters, digits, and `-`, not \
                    four digits, which addresses take for a year";
        return Err(vec![
            Problem::new(code_of(&error), file, message)
                .at(key.position)
                .setting(format!("{setting}.base"))
                .help(Some(help.to_owned())),
        ]);
    }
    declared.with_address(base, permalink).map_err(|error| {
        // Only a set `permalink` is refused.
        permalink_leaf.map_or_else(Vec::new, |leaf| match error {
            InvalidValue::WrongShape { .. } => vec![
                Problem::new(
                    ProblemCode::UnknownSetting,
                    leaf.file,
                    format!("`{}` is not a setting of a hierarchical type", leaf.setting),
                )
                .at(leaf.node.position)
                .setting(&leaf.setting)
                .help(Some(
                    "a hierarchical type's items are at its base and their parents' slugs; \
                     remove `permalink`"
                        .to_owned(),
                )),
            ],
            other => vec![leaf.problem(&other)],
        })
    })
}
