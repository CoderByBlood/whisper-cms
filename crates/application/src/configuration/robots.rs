//! What crawlers may read: the `[robots]` table of a site, and what extensions say in `[discovery]`
//! (specs/038-sitemaps-discovery contracts/configuration.md).

use std::collections::{BTreeMap, BTreeSet};

use domain::configuration::{
    CrawlerName, CrawlerPath, CrawlerRules, CrawlerRulesError, InvalidValue, Rules,
};

use super::validate::nested;
use super::walk::{Leaf, Walk, shown, take};
use super::{CRAWLER_SCHEMA, Field, FieldKind, Key, Node, Problem, ProblemCode, SourceFile, Value};

/// The help of a path that is none.
const PATH_HELP: &str = "write other characters as browsers do, such as `%20` for a space; `*` stands for \
                         anything, and `$` for the end";

/// Which settings have the rules.
struct Settings {
    allow: &'static str,
    disallow: &'static str,
    crawlers: &'static str,
    /// Those of one crawler.
    schema: &'static [Field],
    /// The table with the rules for all, and the help of a problem inside the rules of one crawler that has none
    /// of its own.
    table: &'static str,
    help: &'static str,
}

const OF_SITE: Settings = Settings {
    allow: "robots.allow",
    disallow: "robots.disallow",
    crawlers: "robots.crawlers",
    schema: CRAWLER_SCHEMA,
    table: "[robots]",
    help: "a crawler has `disallow` and `allow`, each a list of paths such as `/drafts/`",
};

const OF_EXTENSION: Settings = Settings {
    allow: "allow",
    disallow: "disallow",
    crawlers: "crawlers",
    schema: DECLARED_SCHEMA,
    table: "[discovery]",
    help: "extensions have only `disallow`, a list of paths such as `/cart/`, for all crawlers and in \
           `[discovery.crawlers.<name>]` for one",
};

/// What an extension says that crawlers may not read, the table `[discovery]` of a manifest.
/// `docs/guide/extensions.md` has the same table, which a test compares.
pub const DISCOVERY_SCHEMA: &[Field] = &[
    Field {
        name: "disallow",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "What no crawler may read, each a path such as `/cart/`. Not `/`: only the owner can shut out all crawlers.",
    },
    Field {
        name: "crawlers",
        kind: FieldKind::Table,
        required: false,
        default: None,
        summary: "What single crawlers may not read beside that, each a `[discovery.crawlers.<name>]` table with `disallow`; `/` for everything.",
    },
];

/// The settings of one crawler there.
const DECLARED_SCHEMA: &[Field] = &[Field {
    name: "disallow",
    kind: FieldKind::StringArray,
    required: true,
    default: None,
    summary: "What it may not read.",
}];

/// The rules that the site that `walk` reads has for crawlers; their problems go into `problems`.
pub(super) fn crawler_rules(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> CrawlerRules {
    all_rules(walk, &OF_SITE, problems)
}

/// What the extension whose table `[discovery]` is at `leaf` says that crawlers may not read.
///
/// # Errors
///
/// Every problem, by its whole setting.
pub(crate) fn declared_rules(leaf: &Leaf<'_>) -> Result<CrawlerRules, Vec<Problem>> {
    leaf.table()?;
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: leaf.node.clone(),
    };
    let walk = Walk::new(&file, DISCOVERY_SCHEMA, leaf.layer, &[]);
    let mut problems = walk.problems.clone();
    let rules = all_rules(&walk, &OF_EXTENSION, &mut problems);
    if problems.is_empty() {
        return Ok(rules);
    }
    let problems = problems.iter();
    let whole = problems.map(|problem| {
        nested(
            problem,
            &leaf.setting,
            leaf.node.position,
            OF_EXTENSION.help,
        )
    });
    Err(whole.collect())
}

/// The rules that `walk` has in `settings`; their problems go into `problems`.
fn all_rules(walk: &Walk<'_>, settings: &Settings, problems: &mut Vec<Problem>) -> CrawlerRules {
    let all = [walk.leaf(settings.allow), walk.leaf(settings.disallow)];
    let all = rules(all, problems);
    let Some(leaf) = walk.leaf(settings.crawlers) else {
        return CrawlerRules::new(all, BTreeMap::new()).unwrap_or_default();
    };
    let named = take(Some(crawlers(leaf, settings)), problems).unwrap_or_default();
    let rules = CrawlerRules::new(all, named).map_err(|error| {
        let error = match error {
            CrawlerRulesError::TooManyNamed => InvalidValue::TooMany {
                max: CrawlerRules::MAX_NAMED,
            },
            CrawlerRulesError::TooLong => InvalidValue::CrawlerRulesTooLong,
        };
        vec![leaf.problem(&error)]
    });
    take(Some(rules), problems).unwrap_or_default()
}

/// The paths that the settings `allow` and `disallow` list, whose problems go into `problems`.
fn rules([allow, disallow]: [Option<&Leaf<'_>>; 2], problems: &mut Vec<Problem>) -> Rules {
    let allowed = take(allow.map(paths), problems).unwrap_or_default();
    let disallowed = take(disallow.map(paths), problems).unwrap_or_default();
    Rules::new(allowed, disallowed).unwrap_or_else(|| {
        let max = Rules::MAX;
        let too_many = |leaf: &Leaf<'_>| {
            let help = format!("`allow` and `disallow` can have {max} paths together");
            leaf.problem(&InvalidValue::TooMany { max })
                .help(Some(help))
        };
        problems.extend(disallow.or(allow).map(too_many));
        Rules::default()
    })
}

/// The paths in the list at `leaf`.
fn paths(leaf: &Leaf<'_>) -> Result<BTreeSet<CrawlerPath>, Vec<Problem>> {
    let Value::Array(entries) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let mut problems = Vec::new();
    let mut found = BTreeSet::new();
    for entry in entries {
        match &entry.value {
            Value::String(text) => {
                if let Some(path) = CrawlerPath::new(text) {
                    found.insert(path);
                } else {
                    let problem = leaf.problem(&InvalidValue::CrawlerPath);
                    problems.push(problem.at(entry.position).help(Some(PATH_HELP.to_owned())));
                }
            }
            other => problems.push(leaf.wrong_type(other).at(entry.position)),
        }
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(problems)
    }
}

/// The rules in the table `leaf` of `settings`, by crawler.
fn crawlers(
    leaf: &Leaf<'_>,
    settings: &Settings,
) -> Result<BTreeMap<CrawlerName, Rules>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut all: BTreeMap<CrawlerName, Rules> = BTreeMap::new();
    for (key, node) in leaf.table()? {
        let setting = format!("{}.{}", leaf.setting, shown(&key.name));
        let wrong = |message: String| {
            let problem = Problem::new(ProblemCode::InvalidValue, leaf.file, message);
            problem.at(key.position).setting(&setting)
        };
        let rules = of_one((leaf, settings), &setting, key, node, &mut problems);
        let Some(name) = CrawlerName::new(&key.name) else {
            let message = format!(
                "the name of `{setting}` must have 1 to {} letters, `_`, and `-`",
                CrawlerName::MAX
            );
            let help = format!(
                "write what the crawler calls itself in robots.txt, such as `GPTBot`; rules for all are directly \
                 in `{}`",
                settings.table
            );
            problems.push(wrong(message).help(Some(help)));
            continue;
        };
        if let Some((same, _)) = all.get_key_value(&name) {
            let message =
                format!("`{setting}` is the crawler `{same}` again: capitals make no difference");
            problems.push(wrong(message).help(Some("write its rules in one table".to_owned())));
        }
        all.insert(name, rules);
    }
    if problems.is_empty() {
        Ok(all)
    } else {
        Err(problems)
    }
}

/// The rules of the crawler with the table `node`, which `leaf` has as `setting`, by `key`; their problems go into
/// `problems`.
fn of_one(
    (leaf, settings): (&Leaf<'_>, &Settings),
    setting: &str,
    key: &Key,
    node: &Node,
    problems: &mut Vec<Problem>,
) -> Rules {
    if !matches!(node.value, Value::Table(_)) {
        let kind = node.value.kind();
        let message = format!("`{setting}` must be a table, but is {kind}");
        let problem = Problem::new(ProblemCode::WrongType, leaf.file, message);
        let problem = problem.at(node.position).setting(setting);
        problems.push(
            problem
                .expected("a table")
                .help(Some(settings.help.to_owned())),
        );
        return Rules::default();
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, settings.schema, leaf.layer, &[]);
    let mut own = walk.problems.clone();
    let rules = rules([walk.leaf("allow"), walk.leaf("disallow")], &mut own);
    let own = own.iter();
    problems.extend(own.map(|problem| nested(problem, setting, key.position, settings.help)));
    rules
}
