//! What the ingress controller goes by: the `[rate_limit]` and `[[cors]]` of `site.toml`, and the
//! trusted proxies of the instance settings (specs/019-ingress-controller
//! contracts/configuration.md).

use domain::address::Address;
use domain::configuration::{BaseAddress, InvalidValue};
use domain::ingress::{
    CorsError, CorsRule, CorsRules, MAX_CORS_RULES, MAX_ORIGINS, Network, Origin, RateLimit,
    TrustedProxies,
};

use super::validate::nested;
use super::walk::{Leaf, Walk, take};
use super::{CORS_SCHEMA, FieldKind, Node, Position, Problem, ProblemCode, SourceFile, Value};

/// The help of a rate limit that is refused.
const RATE_HELP: &str = "write a whole number, or `enabled = false` for no limit";

/// The help of a problem inside a rule that has none of its own.
const RULE_HELP: &str = "a rule has `path` and `origins`";

/// The help of a path that is refused.
const PATH_HELP: &str = "write a path on the site, such as `/media/`, or that of its home page for \
                         the whole site";

/// The help of origins that are refused.
const ORIGINS_HELP: &str = "list other websites, such as `[\"https://app.example.com\"]`, or \
                            `[\"*\"]` for every one";

/// The help of trusted proxies that are refused.
const PROXIES_HELP: &str = "list the addresses of the machines that pass requests on, such as \
                            `[\"10.0.0.5\", \"192.168.0.0/24\"]`, or `[]` for none";

/// What stands for every origin.
const EVERY: &str = "*";

/// The limit `walk` sets for one visitor, `None` when it is switched off; its problems go into
/// `problems`.
pub(super) fn site_rate_limit(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<RateLimit> {
    let enabled = take(
        Some(
            walk.leaf("rate_limit.enabled")
                .map_or(Ok(true), Leaf::boolean),
        ),
        problems,
    );
    let default = i64::from(RateLimit::default().requests_per_minute());
    // Each number is checked alone, so that a wrong one does not hide the other.
    let mut number = |name: &str, check: fn(i64) -> Result<RateLimit, InvalidValue>| {
        take(
            walk.leaf(name).map(|leaf| {
                leaf.integer()
                    .and_then(|value| leaf.check(check(value)).map(|_| value))
                    .map_err(|found| helped(found, RATE_HELP))
            }),
            problems,
        )
    };
    let rate = number("rate_limit.requests_per_minute", |value| {
        RateLimit::new(value, None)
    });
    let burst = number("rate_limit.burst", |value| RateLimit::new(1, Some(value)));
    let limit = RateLimit::new(rate.unwrap_or(default), burst).ok();
    limit.filter(|_| enabled != Some(false))
}

/// The trusted proxies `walk` names; their problems go into `problems`.
pub(super) fn trusted_proxies(
    walk: Option<&Walk<'_>>,
    problems: &mut Vec<Problem>,
) -> TrustedProxies {
    take(
        walk.and_then(|walk| walk.leaf("server.trusted_proxies"))
            .map(|leaf| {
                texts(leaf, PROXIES_HELP, Network::parse)
                    .and_then(|networks| {
                        let networks = networks.into_iter().map(|(network, _)| network);
                        leaf.check(TrustedProxies::new(networks.collect()))
                    })
                    .map_err(|found| helped(found, PROXIES_HELP))
            }),
        problems,
    )
    .unwrap_or_default()
}

/// The CORS rules of `walk`, on a site at `base`, which is `None` when it is invalid itself; their
/// problems go into `problems`.
pub(super) fn site_cors(
    walk: &Walk<'_>,
    base: Option<&BaseAddress>,
    problems: &mut Vec<Problem>,
) -> Option<CorsRules> {
    let Some(leaf) = walk.leaf("cors") else {
        return Some(CorsRules::default());
    };
    let Value::Array(entries) = &leaf.node.value else {
        let problem = leaf.wrong_type(&leaf.node.value);
        let help = format!("write each rule as a `[[cors]]` table; {RULE_HELP}");
        problems.push(problem.help(Some(help)));
        return None;
    };
    let before = problems.len();
    let rules: Vec<(CorsRule, Position)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, node)| rule(leaf, node, &format!("cors[{index}]"), base, problems))
        .collect();
    if problems.len() > before {
        return None;
    }
    let (rules, positions): (Vec<CorsRule>, Vec<Position>) = rules.into_iter().unzip();
    CorsRules::new(rules)
        .map_err(|errors| {
            problems.extend(errors.iter().map(|error| {
                match *error {
                    CorsError::Duplicate { first, second } => {
                        let setting = format!("cors[{second}].path");
                        let message = format!("`{setting}` is the same as `cors[{first}].path`");
                        let at = positions.get(second).copied();
                        Problem::new(ProblemCode::InvalidValue, leaf.file, message)
                            .at(at.unwrap_or(leaf.node.position))
                            .setting(setting)
                            .help(Some("join the origins of the two in one rule".to_owned()))
                    }
                    _ => leaf
                        .problem(&InvalidValue::TooMany {
                            max: MAX_CORS_RULES,
                        })
                        .help(Some("give paths above others one rule".to_owned())),
                }
            }));
        })
        .ok()
}

/// The rule `node` is, at `setting`, and where its path is written.
fn rule(
    leaf: &Leaf<'_>,
    node: &Node,
    setting: &str,
    base: Option<&BaseAddress>,
    problems: &mut Vec<Problem>,
) -> Option<(CorsRule, Position)> {
    if !matches!(node.value, Value::Table(_)) {
        let message = format!("`{setting}` must be a table, but is {}", node.value.kind());
        problems.push(
            Problem::new(ProblemCode::WrongType, leaf.file, message)
                .at(node.position)
                .setting(setting)
                .expected(FieldKind::Table.article())
                .help(Some(RULE_HELP.to_owned())),
        );
        return None;
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, CORS_SCHEMA, leaf.layer, &[]);
    problems.extend(
        walk.problems
            .iter()
            .map(|problem| nested(problem, setting, node.position, RULE_HELP)),
    );
    let leaf_of = |name: &str| {
        walk.leaf(name).map(|found| Leaf {
            file: leaf.file,
            field: found.field,
            setting: format!("{setting}.{name}"),
            node: found.node,
            layer: found.layer,
        })
    };
    let path = leaf_of("path").and_then(|leaf| {
        take(Some(path(&leaf, base)), problems)
            .flatten()
            .map(|path| (path, leaf.node.position))
    });
    let permitted = take(leaf_of("origins").map(|leaf| permitted(&leaf)), problems);
    path.zip(permitted)
        .and_then(|((path, position), permitted)| {
            match permitted {
                None => Some(CorsRule::everyone(path)),
                Some(origins) => CorsRule::named(path, origins).ok(),
            }
            .map(|rule| (rule, position))
        })
}

/// The path at `leaf`, when there is a `base` to read it with.
fn path(leaf: &Leaf<'_>, base: Option<&BaseAddress>) -> Result<Option<Address>, Vec<Problem>> {
    let path = leaf
        .string()
        .and_then(|text| {
            base.map(|base| leaf.check(CorsRule::parse_path(text, base)))
                .transpose()
        })
        .map_err(|found| helped(found, PATH_HELP))?;
    if path.as_ref().is_some_and(Address::is_servers) {
        let message = format!(
            "`{}` is at `/_whisper/`, where the server's own addresses are",
            leaf.setting
        );
        return Err(vec![
            Problem::new(ProblemCode::ReservedAddress, leaf.file, message)
                .at(leaf.node.position)
                .setting(&leaf.setting)
                .help(Some(PATH_HELP.to_owned())),
        ]);
    }
    Ok(path)
}

/// The origins at `leaf`, `None` for every one.
fn permitted(leaf: &Leaf<'_>) -> Result<Option<Vec<Origin>>, Vec<Problem>> {
    let every = |node: &Node| matches!(&node.value, Value::String(text) if text == EVERY);
    let entries: &[Node] = match &leaf.node.value {
        Value::Array(entries) => entries,
        _ => &[],
    };
    if let Some(star) = entries.iter().find(|node| every(node)) {
        return if entries.len() == 1 {
            Ok(None)
        } else {
            let message = format!(
                "`{}` has `*`, which stands for every origin, beside others",
                leaf.setting
            );
            Err(vec![refused(leaf, star.position, message, ORIGINS_HELP)])
        };
    }
    let (origins, positions): (Vec<Origin>, Vec<Position>) =
        texts(leaf, ORIGINS_HELP, Origin::parse)?
            .into_iter()
            .unzip();
    // Checked with any path here, where each origin's place is known.
    CorsRule::named(Address::home(), origins.clone())
        .map(|_| Some(origins))
        .map_err(|errors| {
            let problem = |error: &CorsError| match *error {
                CorsError::Duplicate { first, second } => {
                    let (one, other) = (first.saturating_add(1), second.saturating_add(1));
                    let message = format!(
                        "entry {other} of `{}` is the same as entry {one}",
                        leaf.setting
                    );
                    let position = positions.get(second).copied();
                    let position = position.unwrap_or(leaf.node.position);
                    refused(leaf, position, message, "remove one of the two")
                }
                CorsError::NoOrigin => leaf
                    .problem(&InvalidValue::TooFew { min: 1 })
                    .help(Some(ORIGINS_HELP.to_owned())),
                CorsError::TooMany => leaf
                    .problem(&InvalidValue::TooMany { max: MAX_ORIGINS })
                    .help(Some(ORIGINS_HELP.to_owned())),
            };
            errors.iter().map(problem).collect()
        })
}

/// Each text of the list at `leaf`, read with `parse`, and where it is written.
pub(super) fn texts<T>(
    leaf: &Leaf<'_>,
    help: &str,
    parse: fn(&str) -> Result<T, InvalidValue>,
) -> Result<Vec<(T, Position)>, Vec<Problem>> {
    let Value::Array(entries) = &leaf.node.value else {
        return Err(helped(vec![leaf.wrong_type(&leaf.node.value)], help));
    };
    let mut problems = Vec::new();
    let mut values = Vec::new();
    for entry in entries {
        match &entry.value {
            Value::String(text) => match parse(text) {
                Ok(value) => values.push((value, entry.position)),
                Err(error) => {
                    let message = format!("a value in `{}` {error}", leaf.setting);
                    problems.push(refused(leaf, entry.position, message, help));
                }
            },
            other => {
                let message = format!(
                    "each of `{}` must be a string, but one is {}",
                    leaf.setting,
                    other.kind()
                );
                problems.push(
                    Problem::new(ProblemCode::WrongType, leaf.file, message)
                        .at(entry.position)
                        .setting(&leaf.setting)
                        .expected(FieldKind::StringArray.article())
                        .help(Some(help.to_owned())),
                );
            }
        }
    }
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems)
    }
}

/// The problem that `message` tells of a value of `leaf` at `position`.
pub(super) fn refused(leaf: &Leaf<'_>, position: Position, message: String, help: &str) -> Problem {
    Problem::new(ProblemCode::InvalidValue, leaf.file, message)
        .at(position)
        .setting(&leaf.setting)
        .help(Some(help.to_owned()))
}

/// `found`, with `help` where there is none.
pub(super) fn helped(found: Vec<Problem>, help: &str) -> Vec<Problem> {
    found
        .into_iter()
        .map(|problem| {
            let own = problem.help.clone();
            problem.help(own.or_else(|| Some(help.to_owned())))
        })
        .collect()
}
