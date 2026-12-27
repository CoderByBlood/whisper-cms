//! The redirects of `site.toml`: its `[[redirects]]` entries, and
//! `permalinks.automatic_redirects` (specs/015-redirects research R1 and R6).

use domain::address::Address;
use domain::configuration::{BaseAddress, InvalidValue, SiteConfiguration};
use domain::discovery::DiscoveryFile;
use domain::redirect::{Declared, Destination, RedirectError, Redirects};

use super::validate::nested;
use super::walk::{Leaf, Walk, shown, take};
use super::{FieldKind, Node, Position, Problem, ProblemCode, REDIRECT_SCHEMA, SourceFile, Value};

/// The help of a problem inside an entry that has none of its own.
const ENTRY_HELP: &str = "a redirect has `from`, `to`, and optionally `permanent` and `below`";

/// The help of a source the settings refuse.
const FROM_HELP: &str = "write the old address as a path on the site, such as `/old-shop/`";

/// The help of a destination the settings refuse.
const TO_HELP: &str = "write a path on the site, such as `/shop/`, or an `https://` address";

/// The redirects `walk` gives, on a site at `base`, which is `None` when it is invalid itself;
/// their problems go into `problems`.
pub(super) fn site_redirects(
    walk: &Walk<'_>,
    base: Option<&BaseAddress>,
    problems: &mut Vec<Problem>,
) -> Option<Redirects> {
    let automatic = take(
        Some(
            walk.leaf("permalinks.automatic_redirects")
                .map_or(Ok(true), Leaf::boolean),
        ),
        problems,
    );
    let declared = take(
        Some(walk.leaf("redirects").map_or(Ok(Some(Vec::new())), |leaf| {
            entries(leaf).and_then(|entries| declared(leaf, entries, base))
        })),
        problems,
    )
    .flatten()?;
    let (declared, positions): (Vec<Declared>, Vec<Position>) = declared.into_iter().unzip();
    Redirects::new(automatic?, declared.clone())
        .map_err(|errors| {
            let checked = walk.leaf("redirects").zip(base);
            problems.extend(checked.into_iter().flat_map(|(leaf, base)| {
                errors
                    .iter()
                    .map(|error| {
                        let (place, problem) = refused(leaf, base, &declared, error);
                        let written = place.and_then(|place| positions.get(place));
                        problem.at(written.copied().unwrap_or(leaf.node.position))
                    })
                    .collect::<Vec<_>>()
            }));
        })
        .ok()
}

/// The problems of the redirects that `walk` declares from an address at which `site` has a file for crawlers or
/// browsers, which nobody would follow (specs/038-sitemaps-discovery FR-028).
pub(super) fn from_crawler_files(walk: &Walk<'_>, site: &SiteConfiguration) -> Vec<Problem> {
    let nodes = walk.leaf("redirects").map(|leaf| (leaf, entries(leaf)));
    let Some((leaf, Ok(nodes))) = nodes else {
        return Vec::new();
    };
    let declared = site.redirects().declared().iter().zip(nodes);
    let wrong = declared.enumerate().filter_map(|(index, (redirect, node))| {
        let file = site.discovery_files().at(redirect.from().segments())?;
        let setting = format!("redirects[{index}].from");
        let message = format!(
            "`{setting}` is the address of a file that WhisperCMS writes, `{}`",
            file.path()
        );
        let help = match file {
            DiscoveryFile::Robots => "redirect another address; what robots.txt says is in `[robots]`",
            DiscoveryFile::Icon => "redirect another address, or remove `site.icon`",
            _ => {
                "redirect another address, or turn the sitemap off with `enabled = false` below a line `[sitemap]`"
            }
        };
        let problem = Problem::new(ProblemCode::ReservedAddress, leaf.file, message);
        let problem = problem.at(node.position).setting(setting);
        Some(problem.help(Some(help.to_owned())))
    });
    wrong.collect()
}

/// The entries of the array of tables at `leaf`.
fn entries<'a>(leaf: &Leaf<'a>) -> Result<&'a [Node], Vec<Problem>> {
    match &leaf.node.value {
        Value::Array(entries) => Ok(entries),
        other => Err(vec![leaf.wrong_type(other).help(Some(format!(
            "write each redirect as a `[[redirects]]` table; {ENTRY_HELP}"
        )))]),
    }
}

/// Every redirect of `entries`, and where its `from` is written; `None` without a `base` to read their addresses with.
fn declared(
    leaf: &Leaf<'_>,
    entries: &[Node],
    base: Option<&BaseAddress>,
) -> Result<Option<Vec<(Declared, Position)>>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut declared = Vec::new();
    for (index, node) in entries.iter().enumerate() {
        match entry(leaf, node, &format!("redirects[{index}]"), base) {
            Ok(redirect) => declared.extend(redirect),
            Err(found) => problems.extend(found),
        }
    }
    if problems.is_empty() {
        Ok(base.map(|_| declared))
    } else {
        Err(problems)
    }
}

/// The redirect `node` declares, at `setting`, and where its `from` is written.
fn entry(
    leaf: &Leaf<'_>,
    node: &Node,
    setting: &str,
    base: Option<&BaseAddress>,
) -> Result<Option<(Declared, Position)>, Vec<Problem>> {
    if !matches!(node.value, Value::Table(_)) {
        return Err(vec![
            Problem::new(
                ProblemCode::WrongType,
                leaf.file,
                format!("`{setting}` must be a table, but is {}", node.value.kind()),
            )
            .at(node.position)
            .setting(setting)
            .expected(FieldKind::Table.article())
            .help(Some(ENTRY_HELP.to_owned())),
        ]);
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, REDIRECT_SCHEMA, leaf.layer, &[]);
    let mut problems: Vec<Problem> = walk
        .problems
        .iter()
        .map(|problem| nested(problem, setting, node.position, ENTRY_HELP))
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
    let from = take(
        leaf_of("from").map(|l| address(&l, base, FROM_HELP, Declared::source)),
        &mut problems,
    );
    if let Some((leaf, Some(source))) = leaf_of("from").zip(from.as_ref())
        && source.is_servers()
    {
        let message = format!(
            "`{}` is at `/_whisper/`, where the server's own addresses are",
            leaf.setting
        );
        problems.push(
            Problem::new(ProblemCode::ReservedAddress, leaf.file, message)
                .at(leaf.node.position)
                .setting(leaf.setting)
                .help(Some("redirect another address".to_owned())),
        );
    }
    let to_leaf = leaf_of("to");
    let to = take(
        to_leaf
            .as_ref()
            .map(|l| address(l, base, TO_HELP, Destination::parse)),
        &mut problems,
    );
    let mut flag = |name: &str, default: bool| {
        take(
            Some(leaf_of(name).map_or(Ok(default), |l| l.boolean())),
            &mut problems,
        )
    };
    let written = walk
        .leaf("from")
        .map_or(node.position, |leaf| leaf.node.position);
    let permanent = flag("permanent", true);
    let below = flag("below", false);
    match (to_leaf, from.flatten(), to.flatten(), permanent, below) {
        (Some(leaf), Some(from), Some(to), Some(permanent), Some(below)) if problems.is_empty() => {
            Declared::new(from, to, permanent, below)
                .map(|declared| Some((declared, written)))
                .map_err(|error| vec![with_help(&leaf, &error, TO_HELP)])
        }
        _ if problems.is_empty() => Ok(None),
        _ => Err(problems),
    }
}

/// The address `leaf` gives, read with `parse` when there is a `base`.
fn address<T>(
    leaf: &Leaf<'_>,
    base: Option<&BaseAddress>,
    help: &str,
    parse: fn(&str, &BaseAddress) -> Result<T, InvalidValue>,
) -> Result<Option<T>, Vec<Problem>> {
    let text = leaf.string().map_err(|found| {
        let help = || Some(help.to_owned());
        found.into_iter().map(|p| p.help(help())).collect()
    });
    text.and_then(|text| {
        base.map(|base| parse(text, base))
            .transpose()
            .map_err(|error| vec![with_help(leaf, &error, help)])
    })
}

/// The problem of `error` at `leaf`, with `help` when the error has none of its own.
fn with_help(leaf: &Leaf<'_>, error: &InvalidValue, help: &str) -> Problem {
    let problem = leaf.problem(error);
    let help = problem.help.clone().or_else(|| Some(help.to_owned()));
    problem.help(help)
}

/// The problem of `error`, found in all of `declared`, which the entries at `leaf` give, and the
/// place of the entry it is at, if it is at one.
fn refused(
    leaf: &Leaf<'_>,
    base: &BaseAddress,
    declared: &[Declared],
    error: &RedirectError,
) -> (Option<usize>, Problem) {
    let from = |place: usize| {
        declared.get(place).map_or_else(String::new, |redirect| {
            format!("`{}`", shown(&site_path(redirect.from(), base)))
        })
    };
    let place = match error {
        RedirectError::TooMany => {
            let max = domain::redirect::MAX_REDIRECTS;
            return (None, leaf.problem(&InvalidValue::TooMany { max }));
        }
        RedirectError::Duplicate { second, .. } => *second,
        RedirectError::Loop(around) => around.first().copied().unwrap_or_default(),
        RedirectError::TooLong(place) => *place,
    };
    let (code, message, help) = match error {
        RedirectError::Duplicate { first, .. } => (
            ProblemCode::DuplicateRedirect,
            format!("{} is also redirected by `redirects[{first}]`", from(place)),
            "remove one of the two; letter case and a trailing `/` make no difference".to_owned(),
        ),
        RedirectError::Loop(around) => {
            let addresses: Vec<String> = around
                .iter()
                .chain(around.first())
                .map(|place| from(*place))
                .collect();
            let entries: Vec<String> = around
                .iter()
                .map(|place| format!("`redirects[{place}]`"))
                .collect();
            (
                ProblemCode::RedirectLoop,
                format!("{} is a loop", addresses.join(" → ")),
                format!("change or remove one of {}", entries.join(", ")),
            )
        }
        _ => (
            ProblemCode::RedirectLoop,
            format!("{} {error}", from(place)),
            "redirect it to the last address directly".to_owned(),
        ),
    };
    let setting = if code == ProblemCode::DuplicateRedirect {
        format!("redirects[{place}].from")
    } else {
        format!("redirects[{place}]")
    };
    let problem = Problem::new(code, leaf.file, message);
    (Some(place), problem.setting(setting).help(Some(help)))
}

/// `address` as a path on the site at `base`, as a browser shows it.
pub(crate) fn site_path(address: &Address, base: &BaseAddress) -> String {
    format!(
        "{}{}",
        base.path(),
        address.to_string().trim_start_matches('/')
    )
}
