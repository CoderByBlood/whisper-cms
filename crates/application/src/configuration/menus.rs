//! The menus of `site.toml`: `[menus]`, and `[menu_locations]`, which assigns them
//! (specs/034-navigation-menus contracts/configuration.md).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::content::{
    ContentId, ContentKind, ContentPath, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermId,
    TermPath,
};
use domain::menu::{Entry, Label, LocationName, Menu, MenuAddress, MenuName, MenuTarget, Menus};

use super::types::keys_of;
use super::validate::{code_of, nested};
use super::walk::{Leaf, Walk, shown, suggestion, take};
use super::{Key, MENU_ENTRY_SCHEMA, Node, Problem, ProblemCode, SourceFile, Value};

/// The help of a problem inside an entry that has none of its own.
const ENTRY_HELP: &str = "an entry has a `label`, one of `front_page`, `item`, `term`, `listing`, and \
                          `address`, and entries `below` it";

/// The settings of which an entry has at most one.
const TARGETS: [&str; 5] = ["front_page", "item", "term", "listing", "address"];

/// What the entries of a menu are read with. Types and taxonomies are `None` when they have problems of
/// their own, and what names one of them is then left alone.
pub(super) struct Known<'a> {
    pub(super) types: Option<&'a ContentTypes>,
    pub(super) taxonomies: Option<&'a Taxonomies>,
}

/// The menus that `walk` gives, whose problems go into `problems`. Whether the items and terms that
/// they lead to are there is a question to the content.
pub(super) fn site_menus(walk: &Walk<'_>, known: &Known<'_>, problems: &mut Vec<Problem>) -> Menus {
    let menus = walk.leaf("menus").map(|leaf| {
        let entries = leaf.table()?;
        let mut problems = Vec::new();
        let menus = entries.iter().filter_map(|(key, node)| {
            let at = inside(leaf, format!("menus.{}", key.name), node);
            let menu = menu(&at, known, &mut problems);
            let name = take(Some(named(&at, key, MenuName::new)), &mut problems);
            name.zip(menu)
        });
        let menus: BTreeMap<_, _> = menus.collect();
        // The names are checked below, so only their number is left.
        problems.extend(
            leaf.check(Menus::new(menus.clone(), BTreeMap::new()))
                .err()
                .into_iter()
                .flatten(),
        );
        if problems.is_empty() {
            Ok(menus)
        } else {
            Err(problems)
        }
    });
    let menus = take(menus, problems).unwrap_or_default();
    let assigned = walk
        .leaf("menu_locations")
        .map(|leaf| assigned(leaf, &keys_of(walk, "menus")));
    let assigned = take(assigned, problems).unwrap_or_default();
    Menus::new(menus, assigned).unwrap_or_default()
}

/// The setting `name`, whose value is `node`, in the table of `leaf`.
pub(super) fn inside<'a>(leaf: &Leaf<'a>, name: String, node: &'a Node) -> Leaf<'a> {
    Leaf {
        file: leaf.file,
        field: leaf.field,
        setting: name,
        node,
        layer: leaf.layer,
    }
}

/// The name in `key`, which is that of the setting `at`.
pub(super) fn named<T>(
    at: &Leaf<'_>,
    key: &Key,
    read: fn(&str) -> Result<T, InvalidValue>,
) -> Result<T, Vec<Problem>> {
    read(&key.name).map_err(|error| {
        let message = format!("the name `{}` {error}", shown(&key.name));
        let problem = Problem::new(code_of(&error), at.file, message);
        vec![problem.at(key.position).setting(&at.setting)]
    })
}

/// Which menu each location has, by the table `leaf`; `menus` are the names that the site gives its
/// menus, valid or not.
fn assigned(
    leaf: &Leaf<'_>,
    menus: &[String],
) -> Result<BTreeMap<LocationName, MenuName>, Vec<Problem>> {
    let entries = leaf.table()?;
    let mut problems = Vec::new();
    let mut assigned = BTreeMap::new();
    for (key, node) in entries {
        let at = inside(leaf, format!("menu_locations.{}", key.name), node);
        let location = take(Some(named(&at, key, LocationName::new)), &mut problems);
        let menu = match &node.value {
            Value::String(_) => menu_named(&at, menus),
            other => {
                let message = format!(
                    "`{}` must be the name of a menu, but is {}",
                    at.setting,
                    other.kind()
                );
                let problem = Problem::new(ProblemCode::WrongType, at.file, message);
                Err(vec![
                    problem
                        .at(node.position)
                        .setting(&at.setting)
                        .expected("a string"),
                ])
            }
        };
        let menu = take(Some(menu), &mut problems);
        assigned.extend(location.zip(menu));
    }
    if problems.is_empty() {
        Ok(assigned)
    } else {
        Err(problems)
    }
}

/// The menu that `leaf` names, which must be one of `menus`.
pub(super) fn menu_named(leaf: &Leaf<'_>, menus: &[String]) -> Result<MenuName, Vec<Problem>> {
    let text = leaf.string()?;
    let menu = leaf.check(MenuName::new(text))?;
    if menus.iter().any(|one| one == text) {
        return Ok(menu);
    }
    let close = suggestion(text, menus.iter().map(String::as_str));
    let help = close.map_or_else(
        || format!("write the menu as `[[menus.{menu}]]`, or remove the line"),
        |close| format!("did you mean `{close}`?"),
    );
    let problem = leaf.problem(&InvalidValue::UnknownMenu { menu });
    Err(vec![problem.help(Some(help))])
}

/// The setting `name` of the table at `at`, which `walk` reads.
pub(super) fn within<'a>(walk: &Walk<'a>, at: &Leaf<'a>, name: &str) -> Option<Leaf<'a>> {
    let leaf = walk.leaf(name)?;
    let setting = format!("{}.{name}", at.setting);
    Some(Leaf {
        setting,
        file: at.file,
        field: leaf.field,
        node: leaf.node,
        layer: leaf.layer,
    })
}

/// The menu at `leaf`, if nothing is wrong with it.
fn menu(leaf: &Leaf<'_>, known: &Known<'_>, problems: &mut Vec<Problem>) -> Option<Menu> {
    let entries = entries(leaf, 1, known, problems)?;
    take(Some(leaf.check(Menu::new(entries))), problems)
}

/// The entries of the list at `leaf`, on `level`, if nothing is wrong with them.
fn entries(
    leaf: &Leaf<'_>,
    level: usize,
    known: &Known<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Vec<Entry>> {
    let Value::Array(nodes) = &leaf.node.value else {
        let message = format!(
            "`{}` must be a list of entries, but is {}",
            leaf.setting,
            leaf.node.value.kind()
        );
        let problem = Problem::new(ProblemCode::WrongType, leaf.file, message)
            .at(leaf.node.position)
            .setting(&leaf.setting)
            .expected("an array of tables");
        problems.push(problem.help(Some(ENTRY_HELP.to_owned())));
        return None;
    };
    // Not read further, so that nobody can write a file that takes long to read.
    if level > Menu::MAX_LEVELS && !nodes.is_empty() {
        let max = Menu::MAX_LEVELS;
        let message = format!(
            "`{}` is below level {max}, the last that a menu can have",
            leaf.setting
        );
        let problem = Problem::new(ProblemCode::InvalidValue, leaf.file, message);
        let problem = problem.at(leaf.node.position).setting(&leaf.setting);
        problems.push(problem.help(Some("move these entries up".to_owned())));
        return None;
    }
    let read = nodes.iter().enumerate().map(|(index, node)| {
        let setting = format!("{}[{index}]", leaf.setting);
        entry(&inside(leaf, setting, node), level, known, problems)
    });
    // Each entry is read, whatever is wrong with those before it.
    let read: Vec<Option<Entry>> = read.collect();
    read.into_iter().collect()
}

/// The entry at `at`, if nothing is wrong with it.
fn entry(
    at: &Leaf<'_>,
    level: usize,
    known: &Known<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Entry> {
    if !matches!(at.node.value, Value::Table(_)) {
        let message = format!(
            "`{}` must be a table, but is {}",
            at.setting,
            at.node.value.kind()
        );
        let problem = Problem::new(ProblemCode::WrongType, at.file, message)
            .at(at.node.position)
            .setting(&at.setting)
            .expected("a table");
        problems.push(problem.help(Some(ENTRY_HELP.to_owned())));
        return None;
    }
    let file = SourceFile {
        path: at.file.to_path_buf(),
        root: at.node.clone(),
    };
    let walk = Walk::new(&file, MENU_ENTRY_SCHEMA, at.layer, &[]);
    let before = problems.len();
    let own = walk.problems.iter();
    problems.extend(own.map(|one| nested(one, &at.setting, at.node.position, ENTRY_HELP)));
    let leaf_of = |name: &str| within(&walk, at, name);
    let label = leaf_of("label").map(|leaf| {
        let text = leaf.string()?;
        leaf.check(Label::new(text))
    });
    let label = take(label, problems);
    let written: Vec<_> = TARGETS
        .into_iter()
        .filter_map(|name| Some((name, leaf_of(name)?)))
        .collect();
    if let [(first, _), (second, leaf), ..] = written.as_slice() {
        let message = format!(
            "`{}` leads to two targets, `{first}` and `{second}`",
            at.setting
        );
        let problem = Problem::new(ProblemCode::InvalidValue, at.file, message);
        let problem = problem.at(leaf.node.position).setting(&at.setting);
        let help = "keep one of them, and write the other as an entry of its own";
        problems.push(problem.help(Some(help.to_owned())));
    }
    let target = written
        .first()
        .map(|(name, leaf)| target(name, leaf, known));
    let target = take(target, problems);
    let below = leaf_of("below").map(|leaf| entries(&leaf, level + 1, known, problems));
    let below = below.flatten().unwrap_or_default();
    // With a problem in it, what is missing may only be what could not be read; so it is with a target
    // that names a type or taxonomy with a problem of its own.
    let unread = target.is_none() && !written.is_empty();
    if unread || problems.len() > before {
        return None;
    }
    let entry = Entry::new(label, target, below).map_err(|error| {
        let help = "give it a `label`, and a target or entries `below` it";
        vec![at.problem(&error).help(Some(help.to_owned()))]
    });
    take(Some(entry), problems)
}

/// The target that the setting `name` at `leaf` gives.
fn target(name: &str, leaf: &Leaf<'_>, known: &Known<'_>) -> Result<MenuTarget, Vec<Problem>> {
    match name {
        "front_page" => {
            let reason = "must be `true`, or left out";
            let said = leaf.boolean()?.then_some(MenuTarget::FrontPage);
            leaf.check(said.ok_or(InvalidValue::Malformed { reason }))
        }
        "item" => item(leaf, known).map(MenuTarget::Item),
        "term" => term(leaf, known).map(MenuTarget::Term),
        "listing" => {
            let kind = kind_of(leaf, leaf.string()?, known)?;
            let reason = "names pages, which have no listing";
            let listed = Some(kind).filter(|kind| *kind != ContentKind::Page);
            leaf.check(listed.ok_or(InvalidValue::Malformed { reason }))
                .map(MenuTarget::Listing)
        }
        _ => leaf
            .check(MenuAddress::new(leaf.string()?))
            .map(MenuTarget::Address),
    }
}

/// The item that `leaf` names by its file.
fn item(leaf: &Leaf<'_>, known: &Known<'_>) -> Result<ContentId, Vec<Problem>> {
    let text = leaf.string()?;
    let parts = text.split_once('/');
    let parts =
        parts.filter(|(folder, path)| *folder != "content" && path.strip_suffix(".md").is_none());
    let (folder, path) = leaf.check(parts.ok_or(InvalidValue::Malformed {
        reason: "must be the path of a file below `content/`, without `.md`, such as `pages/about`",
    }))?;
    let path = leaf.check(ContentPath::new(path))?;
    Ok(ContentId::new(kind_of(leaf, folder, known)?, path))
}

/// The kind of the items in `folder`, which `leaf` names. A folder that may be that of a type with a
/// problem gives no further one.
pub(super) fn kind_of(
    leaf: &Leaf<'_>,
    folder: &str,
    known: &Known<'_>,
) -> Result<ContentKind, Vec<Problem>> {
    let types = known.types.ok_or_else(Vec::new)?;
    types.kind_of(folder).ok_or_else(|| {
        let folders: Vec<_> = types.kinds().collect();
        let close = suggestion(folder, folders.iter().map(ContentKind::folder));
        vec![unknown(leaf, "content type", folder, close, "types")]
    })
}

/// The term that `leaf` names by its taxonomy and path.
pub(super) fn term(leaf: &Leaf<'_>, known: &Known<'_>) -> Result<TermId, Vec<Problem>> {
    let text = leaf.string()?;
    let parts = text.split_once(':');
    let (name, path) = leaf.check(parts.ok_or(InvalidValue::Malformed {
        reason: "must be a taxonomy and the path of a term in it, such as `categories:boats/sail`",
    }))?;
    let path = leaf.check(TermPath::new(path))?;
    let taxonomy = taxonomy(leaf, name, known)?;
    Ok(TermId::new(taxonomy.slug().clone(), path))
}

/// The taxonomy called `name`, which `leaf` names. One that may have a problem of its own gives no further
/// one.
pub(super) fn taxonomy<'k>(
    leaf: &Leaf<'_>,
    name: &str,
    known: &Known<'k>,
) -> Result<&'k Taxonomy, Vec<Problem>> {
    let taxonomies = known.taxonomies.ok_or_else(Vec::new)?;
    let slug = TaxonomySlug::new(name).ok();
    let found = slug.and_then(|slug| taxonomies.get(&slug));
    found.ok_or_else(|| {
        let slugs = taxonomies.iter().map(|taxonomy| taxonomy.slug().as_str());
        let close = suggestion(name, slugs);
        vec![unknown(leaf, "taxonomy", name, close, "taxonomies")]
    })
}

/// The problem of a `name` at `leaf` that no `what` of the site has; `close` is one like it, and `table`
/// the one where such a thing is declared.
fn unknown(leaf: &Leaf<'_>, what: &str, name: &str, close: Option<&str>, table: &str) -> Problem {
    let name = shown(name);
    let message = format!(
        "`{}` names the {what} `{name}`, which the site does not have",
        leaf.setting
    );
    let help = close.map_or_else(
        || format!("declare it in `[{table}.{name}]`, or name another"),
        |close| format!("did you mean `{close}`?"),
    );
    Problem::new(ProblemCode::InvalidValue, leaf.file, message)
        .at(leaf.node.position)
        .setting(&leaf.setting)
        .help(Some(help))
}
