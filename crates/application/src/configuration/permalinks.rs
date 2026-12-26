//! The permalink settings of `site.toml`: the `[permalinks]` table, and each type's and
//! taxonomy's `base` (specs/014-permalinks-url-resolution research R1).

use domain::address::{PerPage, Permalinks, Segment, Structure};
use domain::configuration::InvalidValue;
use domain::content::{ContentTypes, Taxonomies};

use super::feeds::feeds_base;
use super::front_page::front_page;
use super::search::search_base;
use super::walk::{Layer, Leaf, Walk, take};
use super::{Position, Problem, ProblemCode, SourceFile, TAXONOMY_SCHEMA, TYPE_SCHEMA};

/// The help of a structure the settings refuse.
const STRUCTURE_HELP: &str = "write `/`, then segments each followed by `/`: tokens such as \
                              `{year}` or `{slug}`, or lowercase words; `{slug}` comes last";

/// The help of a base the settings refuse.
const BASE_HELP: &str =
    "give one segment of 1–100 lowercase ASCII letters, digits, and `-`, not four digits";

/// The permalink settings `walk` gives, its defaults for those it leaves out; their problems go
/// into `problems`.
pub(super) fn site_permalinks(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Permalinks> {
    let defaults = Permalinks::default();
    let structure = take(
        Some(
            walk.leaf("permalinks.posts")
                .map_or(Ok(defaults.posts.clone()), structure_of),
        ),
        problems,
    );
    let mut base = |name: &str, default: &Segment| {
        take(
            Some(walk.leaf(name).map_or(Ok(default.clone()), base_of)),
            problems,
        )
    };
    let category_base = base("permalinks.category_base", &defaults.category_base);
    let tag_base = base("permalinks.tag_base", &defaults.tag_base);
    let author_base = base("permalinks.author_base", &defaults.author_base);
    let page_base = base("permalinks.page_base", &defaults.page_base);
    let date_base = take(
        Some(walk.leaf("permalinks.date_base").map_or(Ok(None), |leaf| {
            leaf.string().and_then(|text| {
                if text.is_empty() {
                    Ok(None)
                } else {
                    base_of(leaf).map(Some)
                }
            })
        })),
        problems,
    );
    let per_page = take(
        Some(
            walk.leaf("permalinks.per_page")
                .map_or(Ok(defaults.per_page), |leaf| {
                    leaf.integer().and_then(|count| {
                        let count = u64::try_from(count).unwrap_or_default();
                        leaf.check(PerPage::new(count)).map_err(|found| {
                            let help = "give a number of items from 1 to 100".to_owned();
                            found
                                .into_iter()
                                .map(|problem| problem.help(Some(help.clone())))
                                .collect()
                        })
                    })
                }),
        ),
        problems,
    );
    Some(Permalinks {
        posts: structure?,
        category_base: category_base?,
        tag_base: tag_base?,
        author_base: author_base?,
        page_base: page_base?,
        date_base: date_base?,
        per_page: per_page?,
        search: search_base(walk, problems),
        feeds: feeds_base(walk, problems),
        front: front_page(walk, problems),
    })
}

/// The structure `leaf` gives.
pub(super) fn structure_of(leaf: &Leaf<'_>) -> Result<Structure, Vec<Problem>> {
    leaf.string().and_then(|text| {
        Structure::parse(text)
            .map_err(|error| vec![leaf.problem(&error).help(Some(STRUCTURE_HELP.to_owned()))])
    })
}

/// The base `leaf` gives.
pub(super) fn base_of(leaf: &Leaf<'_>) -> Result<Segment, Vec<Problem>> {
    leaf.string().and_then(|text| {
        Segment::new(text)
            .map_err(|error| vec![leaf.problem(&error).help(Some(BASE_HELP.to_owned()))])
    })
}

/// The problem, if any, of two of the bases of `permalinks`, `types`, and `taxonomies` in the
/// file `walk` walked being the same: at the second setting, or at the first when the second is
/// left to its default.
pub(super) fn same_base(
    walk: &Walk<'_>,
    permalinks: &Permalinks,
    types: &ContentTypes,
    taxonomies: &Taxonomies,
) -> Option<Problem> {
    permalinks.clash(types, taxonomies).map(|(first, second)| {
        let error = InvalidValue::SameBase {
            first: first.clone(),
            second: second.clone(),
        };
        let problem = Problem::new(
            ProblemCode::SameBase,
            walk.file_path(),
            format!("`{second}` {error}"),
        )
        .setting(&second)
        .help(Some(
            "give each archive and type its own first segment; change one of the two".to_owned(),
        ));
        // Defaults never clash, so one of the two is written.
        position(walk, &second)
            .or_else(|| position(walk, &first))
            .into_iter()
            .fold(problem, Problem::at)
    })
}

/// Where the file `walk` walked gives `setting`: a setting of `[permalinks]`, or the `base` of
/// a type or taxonomy, or else that type's or taxonomy's table.
fn position(walk: &Walk<'_>, setting: &str) -> Option<Position> {
    let parts: Vec<&str> = setting.split('.').collect();
    match parts.as_slice() {
        [table, slug, _] => {
            let schema = if *table == "types" {
                TYPE_SCHEMA
            } else {
                TAXONOMY_SCHEMA
            };
            walk.leaf(table)
                .and_then(|leaf| leaf.table().ok())
                .and_then(|entries| entries.iter().find(|(key, _)| key.name == *slug))
                .map(|(key, node)| {
                    let file = SourceFile {
                        path: walk.file_path().to_path_buf(),
                        root: node.clone(),
                    };
                    let nested = Walk::new(&file, schema, Layer::Site, &[]);
                    nested
                        .leaf("base")
                        .map_or(key.position, |leaf| leaf.node.position)
                })
        }
        _ => walk.leaf(setting).map(|leaf| leaf.node.position),
    }
}
