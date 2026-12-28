//! Checking parsed files against their schemas (research R2, R3; FR-006 to FR-010).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::configuration::{
    BaseAddress, BranchName, EnvironmentName, Environments, InstanceSettings, InvalidValue,
    KeySourceSettings, RepositorySource, SchemaVersion, ServerSettings, SiteConfiguration,
    SiteDescription, SiteDirectory, SiteTitle, TimeZoneName, time_zone_names,
};
use domain::content::{
    ContentKind, ContentTypes, Taxonomies, Taxonomy, TaxonomySlug, TermName, TermPath,
};
use domain::extension::PluginOrder;
use domain::media::MediaReference;
use domain::menu::Menus;
use domain::policy::ExtensionId;
use domain::repository::CommitId;
use domain::widget::Regions;

use crate::content::meant;

use super::discovery::{site_discovery, sitemap_settings};
use super::feeds::feed_settings;
use super::fields::site_fields;
use super::html::site_html;
use super::ingress::{site_cors, site_rate_limit, trusted_proxies};
use super::library::site_library;
use super::menus::{Known, site_menus};
use super::outbound::outbound;
use super::permalinks::{base_of, same_base, site_permalinks};
use super::redirects::{from_crawler_files, site_redirects};
use super::regions::site_regions;
use super::robots::crawler_rules;
use super::search::{left_out, site_language};
use super::serving;
use super::types::{keys_of, site_types, type_names};
use super::walk::{Layer, Leaf, Walk, shown, suggestion, take};
use super::{
    COMMAND_LINE, FieldKind, Invalid, Key, Node, Overrides, Position, Problem, ProblemCode,
    SETTINGS_SCHEMA, SITE_SCHEMA, SourceFile, TAXONOMY_SCHEMA, Value,
};

/// Checks a site configuration file and builds the configuration it describes.
///
/// # Errors
///
/// [`Invalid`] with every problem in the file, in position order. When the schema version is not
/// supported, that is the only problem reported, because the rest of the file follows another
/// schema.
pub fn validate_site(file: &SourceFile) -> Result<SiteConfiguration, Invalid> {
    let walk = Walk::new(file, SITE_SCHEMA, Layer::Site, &[]);
    if let Some(problem) = walk.unsupported_schema(SchemaVersion::site) {
        return Err(Invalid::one(problem));
    }
    let mut problems = walk.problems.clone();
    take(
        walk.leaf("schema").map(|l| l.integer().map(drop)),
        &mut problems,
    );
    let (title, description) = named(&walk, &mut problems);
    let base_address = take(
        walk.leaf("site.base_address")
            .map(|l| l.string().and_then(|s| l.check(BaseAddress::parse(s)))),
        &mut problems,
    );
    let time_zone = take(
        Some(
            walk.leaf("site.time_zone")
                .map_or(Ok(TimeZoneName::utc()), |l| {
                    l.string().and_then(|s| l.check(TimeZoneName::parse(s)))
                }),
        ),
        &mut problems,
    );
    let (theme, plugin_order) = extensions(&walk, &mut problems);
    let environments = take(
        walk.leaf("environments")
            .map(|l| l.table().and_then(|entries| environments(l, entries))),
        &mut problems,
    );
    let permalinks = site_permalinks(&walk, &mut problems);
    let redirects = site_redirects(&walk, base_address.as_ref(), &mut problems);
    let html = site_html(&walk, &mut problems);
    let rate_limit = site_rate_limit(&walk, &mut problems);
    let cors = site_cors(&walk, base_address.as_ref(), &mut problems);
    let types = site_types(&walk, &taxonomy_names(&walk), &mut problems);
    let taxonomies = site_taxonomies(&walk, types.as_ref(), &mut problems);
    let types = types.and_then(|types| site_fields(&walk, types, &mut problems));
    if let (Some(permalinks), Some(types), Some(taxonomies)) = (&permalinks, &types, &taxonomies) {
        problems.extend(same_base(&walk, permalinks, types, taxonomies));
    }
    let language = site_language(&walk, &mut problems);
    let left_out = left_out(&walk, "search.leave_out", types.as_ref(), &mut problems);
    let feeds = feed_settings(&walk, &mut problems);
    let discovery = site_discovery(&walk, environments.as_ref(), &mut problems);
    let known = (types.as_ref(), taxonomies.as_ref());
    let sitemap = sitemap_settings(&walk, known, &mut problems);
    let icon = take(walk.leaf("site.icon").map(icon), &mut problems);
    let crawlers = crawler_rules(&walk, &mut problems);
    let (menus, regions) = placed(&walk, known, &mut problems);
    let library = site_library(&walk, &mut problems);
    // The types are checked against the taxonomies above, so the configuration takes them.
    let site = match (
        problems.is_empty(),
        title,
        base_address,
        time_zone,
        environments,
        (taxonomies, types, permalinks, redirects, html),
        cors,
    ) {
        (
            true,
            Some(title),
            Some(base_address),
            Some(time_zone),
            Some(environments),
            (Some(taxonomies), Some(types), Some(permalinks), Some(redirects), Some(html)),
            Some(cors),
        ) => SiteConfiguration::new(title, description, base_address, time_zone, environments)
            .with_redirects(redirects)
            .with_html(html)
            .with_rate_limit(rate_limit)
            .with_cors(cors)
            .with_theme(theme)
            .with_plugin_order(plugin_order)
            .with_language(language)
            .with_search_leaving_out(left_out)
            .with_feeds(feeds)
            .with_discovery(discovery)
            .with_sitemap(sitemap)
            .with_icon(icon)
            .with_crawlers(crawlers)
            .with_menus(menus)
            .with_regions(regions)
            .with_library(library)
            .with_permalinks(permalinks)
            .and_then(|site| site.with_taxonomies(taxonomies).with_content_types(types))
            .ok(),
        _ => None,
    };
    problems.extend(site.iter().flat_map(|site| from_crawler_files(&walk, site)));
    let site = site.filter(|_| problems.is_empty());
    site.ok_or_else(|| Invalid::new(problems))
}

/// The theme and the order of plugins of the site that `walk` describes; their problems go into `problems`.
fn extensions(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> (Option<ExtensionId>, PluginOrder) {
    let theme = walk.leaf("site.theme");
    let theme = theme.map(|l| l.string().and_then(|s| l.check(ExtensionId::parse(s))));
    let order = walk.leaf("site.plugin_order").map(plugin_order);
    let theme = take(theme, problems);
    (theme, take(order, problems).unwrap_or_default())
}

/// The title and the description of the site that `walk` describes; their problems go into `problems`.
fn named(
    walk: &Walk<'_>,
    problems: &mut Vec<Problem>,
) -> (Option<SiteTitle>, Option<SiteDescription>) {
    let title = walk.leaf("site.title");
    let title = title.map(|l| l.string().and_then(|s| l.check(SiteTitle::new(s))));
    let description = walk.leaf("site.description");
    let description =
        description.map(|l| l.string().and_then(|s| l.check(SiteDescription::new(s))));
    (take(title, problems), take(description, problems))
}

/// What the site, which has `types` and `taxonomies`, shows on every page: its menus, and the widgets in its
/// regions.
fn placed(
    walk: &Walk<'_>,
    (types, taxonomies): (Option<&ContentTypes>, Option<&Taxonomies>),
    problems: &mut Vec<Problem>,
) -> (Menus, Regions) {
    let known = Known { types, taxonomies };
    let menus = site_menus(walk, &known, problems);
    let regions = site_regions(walk, &known, &keys_of(walk, "menus"), problems);
    (menus, regions)
}

/// The picture that `leaf` names as the icon of the site.
fn icon(leaf: &Leaf<'_>) -> Result<MediaReference, Vec<Problem>> {
    let named = leaf
        .string()
        .and_then(|text| leaf.check(MediaReference::parse(text)));
    named.map_err(|problems| {
        let meant = meant(leaf.node);
        let help = |problem: Problem| {
            let help = meant.clone().or_else(|| problem.help.clone());
            problem.help(help)
        };
        problems.into_iter().map(help).collect()
    })
}

/// The order of plugins in the list `leaf`, or every name in it that is none.
fn plugin_order(leaf: &Leaf<'_>) -> Result<PluginOrder, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let mut problems = Vec::new();
    let mut names = Vec::new();
    for element in elements {
        let Value::String(name) = &element.value else {
            problems.push(leaf.wrong_type(&element.value).at(element.position));
            continue;
        };
        match ExtensionId::parse(name) {
            Ok(name) => names.push(name),
            Err(error) => problems.push(leaf.problem(&error).at(element.position)),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    PluginOrder::new(names).map_err(|(at, error)| {
        let place = elements.get(at).map(|element| element.position);
        vec![leaf.problem(&error).at(place.unwrap_or(leaf.node.position))]
    })
}

/// The names of the site's taxonomies: the built-ins and those the `taxonomies` table of `walk`
/// gives, valid or not.
fn taxonomy_names(walk: &Walk<'_>) -> Vec<String> {
    [TaxonomySlug::categories(), TaxonomySlug::tags()]
        .iter()
        .map(ToString::to_string)
        .chain(keys_of(walk, "taxonomies"))
        .collect()
}

/// The taxonomies `walk` declares, each classifying posts, pages, or the kinds of `types`, and
/// its default category; their problems go into `problems`. `types` is `None` when the types
/// have problems of their own, and then a taxonomy naming one of them is left alone.
fn site_taxonomies(
    walk: &Walk<'_>,
    types: Option<&ContentTypes>,
    problems: &mut Vec<Problem>,
) -> Option<Taxonomies> {
    let kinds = Kinds {
        types,
        names: type_names(walk),
    };
    let default_category = take(
        walk.leaf("site.default_category")
            .map(|l| l.string().and_then(|s| l.check(TermPath::new(s)))),
        problems,
    );
    match walk.leaf("taxonomies") {
        None => Taxonomies::new(Vec::new(), default_category).ok(),
        Some(leaf) => take(
            Some(
                leaf.table()
                    .and_then(|entries| declared_taxonomies(leaf, entries, &kinds))
                    .and_then(|declared| leaf.check(Taxonomies::new(declared, default_category))),
            ),
            problems,
        ),
    }
}

/// Checks each entry of the `taxonomies` table: a reserved slug is left out, so that only the
/// number declared is left to check.
fn declared_taxonomies(
    leaf: &Leaf<'_>,
    entries: &[(Key, Node)],
    kinds: &Kinds<'_>,
) -> Result<Vec<Taxonomy>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut declared = Vec::new();
    for (key, node) in entries {
        match declared_taxonomy(leaf, key, node, kinds) {
            Ok(taxonomy) => declared.push(taxonomy),
            Err(found) => problems.extend(found),
        }
    }
    if problems.is_empty() {
        Ok(declared)
    } else {
        Err(problems)
    }
}

/// The slug of the taxonomy `key` declares, at `setting`.
fn taxonomy_slug(leaf: &Leaf<'_>, key: &Key, setting: &str) -> Result<TaxonomySlug, Vec<Problem>> {
    let at_key = |code, message: String, help: String| {
        Problem::new(code, leaf.file, message)
            .at(key.position)
            .setting(setting)
            .help(Some(help))
    };
    TaxonomySlug::new(key.name.clone())
        .map_err(|error| {
            let lower = key.name.to_lowercase();
            let rule = "lowercase letters, digits, and `-`, at most 32 characters";
            let help = TaxonomySlug::new(lower.clone()).map_or_else(
                |_| format!("use a slug of {rule}"),
                |_| format!("use `{lower}`, a slug of {rule}"),
            );
            let message = format!("the taxonomy name `{}` {error}", shown(&key.name));
            vec![at_key(code_of(&error), message, help)]
        })
        .and_then(|slug| {
            if slug.is_reserved() {
                let built_in = [TaxonomySlug::categories(), TaxonomySlug::tags()].contains(&slug);
                let why = if built_in {
                    "`categories` and `tags` are built in"
                } else {
                    "it is a front-matter field of every item"
                };
                let error = InvalidValue::ReservedTaxonomy {
                    slug: slug.to_string(),
                };
                let help = format!("{why}; give the taxonomy another name");
                Err(vec![at_key(
                    code_of(&error),
                    format!("`{setting}` {error}"),
                    help,
                )])
            } else {
                Ok(slug)
            }
        })
}

/// The problem with a declaration at `setting` that is not a table, which needs `needs`.
pub(crate) fn not_a_table(leaf: &Leaf<'_>, node: &Node, setting: &str, needs: &str) -> Problem {
    Problem::new(
        ProblemCode::WrongType,
        leaf.file,
        format!("`{setting}` must be a table, but is {}", node.value.kind()),
    )
    .at(node.position)
    .setting(setting)
    .expected(FieldKind::Table.article())
    .help(Some(format!(
        "write it as a table, `[{setting}]`, with {needs}"
    )))
}

/// Checks the taxonomy `key` declares: its slug, then its settings.
fn declared_taxonomy(
    leaf: &Leaf<'_>,
    key: &Key,
    node: &Node,
    kinds: &Kinds<'_>,
) -> Result<Taxonomy, Vec<Problem>> {
    let setting = format!("taxonomies.{}", shown(&key.name));
    let slug = taxonomy_slug(leaf, key, &setting);
    if !matches!(node.value, Value::Table(_)) {
        let mut problems = slug.err().unwrap_or_default();
        problems.push(not_a_table(leaf, node, &setting, "`name` and `kinds`"));
        return Err(problems);
    }
    let file = SourceFile {
        path: leaf.file.to_path_buf(),
        root: node.clone(),
    };
    let walk = Walk::new(&file, TAXONOMY_SCHEMA, leaf.layer, &[]);
    let mut problems: Vec<Problem> = walk
        .problems
        .iter()
        .map(|problem| nested(problem, &setting, key.position, TAXONOMY_HELP))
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
    let name_leaf = leaf_of("name");
    let name = take(
        name_leaf.as_ref().map(|l| {
            l.string().and_then(|s| {
                TermName::new(s).map_err(|error| {
                    let help = "give a name of 1–200 characters on one line";
                    vec![l.problem(&error).help(Some(help.to_owned()))]
                })
            })
        }),
        &mut problems,
    );
    let hierarchical = take(
        Some(leaf_of("hierarchical").map_or(Ok(false), |l| l.boolean())),
        &mut problems,
    );
    let base = take(
        Some(leaf_of("base").as_ref().map(base_of).transpose()),
        &mut problems,
    );
    let kinds_leaf = leaf_of("kinds");
    let taxonomy = take(
        kinds_leaf.as_ref().map(|l| {
            classified(l, kinds).and_then(|kinds| {
                match (slug.as_ref().ok(), name.clone(), hierarchical) {
                    (Some(slug), Some(name), Some(hierarchical)) => {
                        let declared = Taxonomy::new(slug.clone(), name, hierarchical, kinds);
                        declared
                            .map(|taxonomy| Some(taxonomy.with_base(base.clone().flatten())))
                            .map_err(|error| vec![kinds_problem(l, &error)])
                    }
                    _ => Ok(None),
                }
            })
        }),
        &mut problems,
    )
    .flatten();
    problems.extend(slug.err().into_iter().flatten());
    match taxonomy {
        Some(taxonomy) if problems.is_empty() => Ok(taxonomy),
        _ => Err(problems),
    }
}

/// The kinds a taxonomy may classify: posts, pages, and the kinds of `types`; `names` are the
/// names the `types` table gives, valid or not.
struct Kinds<'a> {
    types: Option<&'a ContentTypes>,
    names: Vec<String>,
}

/// The kinds `leaf`, a list of `posts`, `pages`, and declared types, lists. A name of the `types`
/// table that is not a valid type is left out: the type's own problems report it.
fn classified(leaf: &Leaf<'_>, known: &Kinds<'_>) -> Result<BTreeSet<ContentKind>, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        let problem = leaf.wrong_type(&leaf.node.value);
        return Err(vec![problem.help(Some(KINDS_HELP.to_owned()))]);
    };
    let mut kinds = BTreeSet::new();
    let mut problems = Vec::new();
    for element in elements {
        let at = Leaf {
            file: leaf.file,
            field: leaf.field,
            setting: leaf.setting.clone(),
            node: element,
            layer: leaf.layer,
        };
        let kind = match &element.value {
            Value::String(text) => known
                .types
                .map_or_else(
                    || {
                        [ContentKind::Post, ContentKind::Page]
                            .into_iter()
                            .find(|kind| kind.folder() == text)
                    },
                    |types| types.kind_of(text),
                )
                .map(Some)
                .or_else(|| known.names.contains(text).then_some(None))
                .ok_or(InvalidValue::UnknownKind)
                .and_then(|kind| {
                    if kind.is_none_or(|kind| kinds.insert(kind)) {
                        Ok(())
                    } else {
                        Err(InvalidValue::Duplicate)
                    }
                })
                .map_err(|error| kinds_problem(&at, &error)),
            other => Err(Problem::new(
                ProblemCode::WrongType,
                leaf.file,
                format!(
                    "each of `{}` must be a string, but one is {}",
                    leaf.setting,
                    other.kind()
                ),
            )
            .at(element.position)
            .setting(&leaf.setting)
            .expected(FieldKind::String.article())
            .help(Some(KINDS_HELP.to_owned()))),
        };
        problems.extend(kind.err());
    }
    if problems.is_empty() {
        Ok(kinds)
    } else {
        Err(problems)
    }
}

/// How to write a taxonomy's kinds.
const KINDS_HELP: &str = "list the kinds it classifies, such as `kinds = [\"posts\", \"pages\"]`";

/// The problem with the kinds at `leaf`.
fn kinds_problem(leaf: &Leaf<'_>, error: &InvalidValue) -> Problem {
    leaf.problem(error).help(Some(KINDS_HELP.to_owned()))
}

/// The help of a problem inside a taxonomy's table that has none of its own.
const TAXONOMY_HELP: &str =
    "a taxonomy has a `name`, `kinds`, and optionally `hierarchical` and `base`";

/// `problem`, found walking a table on its own, as a problem of `setting`'s table, whose key is
/// at `position`: its setting and message name the whole setting, it is put at the key when it
/// has no place of its own, and it has `help` when it has none of its own.
pub(crate) fn nested(problem: &Problem, setting: &str, position: Position, help: &str) -> Problem {
    let inner = problem.setting.clone().unwrap_or_default();
    let whole = format!("{setting}.{inner}");
    let mut renamed = problem.clone();
    renamed.message = problem
        .message
        .replace(&format!("`{inner}`"), &format!("`{whole}`"));
    renamed.setting = Some(whole);
    renamed.position = problem.position.or(Some(position));
    renamed.help = problem.help.clone().or_else(|| Some(help.to_owned()));
    renamed
}

/// Checks the local instance settings: the settings file, if there is one, with `overrides`
/// taking precedence over it. Relative paths in the file are resolved against the file's
/// directory, and those in `overrides` against `overrides.base`.
///
/// # Errors
///
/// [`Invalid`] with every problem, grouped by the file or [`COMMAND_LINE`] they come from.
pub fn validate_settings(
    file: Option<&SourceFile>,
    overrides: &Overrides,
) -> Result<InstanceSettings, Invalid> {
    let given = given(overrides);
    let walk = file.map(|file| Walk::new(file, SETTINGS_SCHEMA, Layer::Settings, &given));
    let unsupported = walk
        .as_ref()
        .and_then(|walk| walk.unsupported_schema(SchemaVersion::settings));
    if let Some(problem) = unsupported {
        return Err(Invalid::one(problem));
    }
    let mut problems = walk.as_ref().map_or_default(|w| w.problems.clone());
    optional(walk.as_ref(), "schema", &mut problems, |l| {
        l.integer().map(drop)
    });
    let directory = file.map_or_else(PathBuf::new, |f| {
        f.path.parent().map_or_default(Path::to_path_buf)
    });
    let command_line = Path::new(COMMAND_LINE);
    let site_directory = take(
        match &overrides.site_directory {
            Some(path) => Some(SiteDirectory::new(overrides.base.join(path)).map_err(|e| {
                override_problem("site_directory", "--site-dir or WHISPER_SITE_DIR", &e)
            })),
            None => walk
                .as_ref()
                .and_then(|w| w.leaf("site_directory"))
                .map(|l| {
                    l.string()
                        .and_then(|s| l.check(SiteDirectory::new(directory.join(s))))
                }),
        },
        &mut problems,
    );
    let repository = take(
        Some(source(walk.as_ref(), overrides, &directory)),
        &mut problems,
    );
    let certificate = optional(
        walk.as_ref(),
        "repository_certificate",
        &mut problems,
        |l| l.string().map(|s| directory.join(s)),
    );
    let trusted = optional(walk.as_ref(), "trusted_commit", &mut problems, |l| {
        l.string().and_then(|s| l.check(CommitId::parse(s)))
    });
    let secrets = take(
        Some(key_source(
            walk.as_ref(),
            &directory,
            site_directory.as_ref(),
        )),
        &mut problems,
    );
    // A source that is wrong is one.
    let has_source = repository.as_ref().is_none_or(Option::is_some);
    let server = server_settings(
        walk.as_ref(),
        overrides,
        (&directory, has_source),
        &mut problems,
    );
    let outbound = outbound(walk.as_ref(), &mut problems);
    if walk.is_none() && site_directory.is_none() && problems.is_empty() {
        problems.push(
            Problem::new(
                ProblemCode::MissingSetting,
                command_line,
                "no site directory was given",
            )
            .setting("site_directory")
            .help(Some(
                "give a settings file, or --site-dir or WHISPER_SITE_DIR".to_owned(),
            )),
        );
    }
    match (problems.is_empty(), site_directory, repository, secrets) {
        (true, Some(site_directory), Some(repository), Some(secrets)) => {
            Ok(InstanceSettings::new(site_directory, repository)
                .with_repository_certificate(certificate)
                .with_trusted_commit(trusted)
                .with_secrets(secrets)
                .with_server(server)
                .with_outbound(outbound))
        }
        _ => Err(Invalid::new(problems)),
    }
}

/// Where the site's repository comes from, if `overrides` or `walk` say it; paths are relative to `directory`.
fn source(
    walk: Option<&Walk<'_>>,
    overrides: &Overrides,
    directory: &Path,
) -> Result<Option<RepositorySource>, Vec<Problem>> {
    match &overrides.repository {
        Some(text) => RepositorySource::parse(text, &overrides.base)
            .map(Some)
            .map_err(|e| override_problem("repository", "--repository or WHISPER_REPOSITORY", &e)),
        None => { walk.and_then(|walk| walk.leaf("repository")) }
            .map(|leaf| {
                leaf.string()
                    .and_then(|text| leaf.check(RepositorySource::parse(text, directory)))
            })
            .transpose(),
    }
}

/// The settings that `overrides` gives.
fn given(overrides: &Overrides) -> Vec<&'static str> {
    [
        overrides.site_directory.as_ref().map(|_| "site_directory"),
        overrides.repository.as_ref().map(|_| "repository"),
        overrides.listen.as_ref().map(|_| "server.listen"),
        overrides.environment.as_ref().map(|_| "server.environment"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The `[server]` settings (specs/018-server-runtime contracts/whisper-cli.md), with the default for
/// each that is missing or has a problem, which is added to `problems`.
fn server_settings(
    walk: Option<&Walk<'_>>,
    overrides: &Overrides,
    (directory, has_source): (&Path, bool),
    problems: &mut Vec<Problem>,
) -> ServerSettings {
    let default = ServerSettings::default();
    ServerSettings {
        trusted_proxies: trusted_proxies(walk, problems),
        listen: overridable(
            walk,
            ("server.listen", "--listen or WHISPER_LISTEN"),
            overrides.listen.as_deref(),
            problems,
            ServerSettings::listen,
        )
        .unwrap_or(default.listen),
        environment: overridable(
            walk,
            ("server.environment", "--environment or WHISPER_ENVIRONMENT"),
            overrides.environment.as_deref(),
            problems,
            |name| EnvironmentName::new(name),
        ),
        ..walk.map_or(default, |walk| ServerSettings {
            http_listen: serving::http_listen(walk, problems),
            behind_proxy: serving::behind_proxy(walk, problems),
            additional_hosts: serving::additional_hosts(walk, problems),
            certificate: serving::certificate(walk, directory, problems),
            notices: serving::notices(walk, has_source, problems),
            ..ServerSettings::default()
        })
    }
}

/// The optional setting `name`, parsed from the text `given` by what `given_by` names, or else from
/// the file's; its problems are added to `problems`.
fn overridable<T>(
    walk: Option<&Walk<'_>>,
    (name, given_by): (&str, &str),
    given: Option<&str>,
    problems: &mut Vec<Problem>,
    parse: fn(&str) -> Result<T, InvalidValue>,
) -> Option<T> {
    match given {
        Some(text) => take(
            Some(parse(text).map_err(|error| override_problem(name, given_by, &error))),
            problems,
        ),
        None => optional(walk, name, problems, |leaf| {
            leaf.string().and_then(|text| leaf.check(parse(text)))
        }),
    }
}

/// The optional setting `name`, read with `read` when the file has it; its problems are added to
/// `problems`.
fn optional<T>(
    walk: Option<&Walk<'_>>,
    name: &str,
    problems: &mut Vec<Problem>,
    read: impl FnOnce(&Leaf<'_>) -> Result<T, Vec<Problem>>,
) -> Option<T> {
    take(walk.and_then(|w| w.leaf(name)).map(read), problems)
}

/// The `[secrets]` settings: where the protection key comes from (specs/006-secrets-store
/// data-model.md "Settings"). Relative key files are resolved against `directory`.
fn key_source(
    walk: Option<&Walk<'_>>,
    directory: &Path,
    site_directory: Option<&SiteDirectory>,
) -> Result<KeySourceSettings, Vec<Problem>> {
    let key = walk.and_then(|w| w.leaf("secrets.key"));
    let key_file = walk.and_then(|w| w.leaf("secrets.key_file"));
    let kind = key.map_or(Ok("platform"), Leaf::string)?;
    match (kind, key, key_file) {
        ("file", _, Some(leaf)) => {
            let path = directory.join(leaf.string()?);
            leaf.check(
                site_directory.map_or(Ok(KeySourceSettings::File(path.clone())), |site| {
                    KeySourceSettings::file(path, site)
                }),
            )
        }
        ("platform", _, None) => Ok(KeySourceSettings::Platform),
        ("environment", _, None) => Ok(KeySourceSettings::Environment),
        ("platform" | "environment", _, Some(leaf)) => {
            Err(vec![leaf.problem(&InvalidValue::Malformed {
                reason: "is used only when `secrets.key` is \"file\"",
            })])
        }
        ("file", Some(leaf), None) => Err(vec![
            Problem::new(
                ProblemCode::MissingSetting,
                leaf.file,
                "the setting `secrets.key_file` is required when `secrets.key` is \"file\"",
            )
            .at(leaf.node.position)
            .setting("secrets.key_file")
            .expected(FieldKind::String.article()),
        ]),
        (_, leaf, _) => Err(leaf
            .map(|leaf| {
                leaf.problem(&InvalidValue::Malformed {
                    reason: "must be \"platform\", \"file\", or \"environment\"",
                })
            })
            .into_iter()
            .collect()),
    }
}

/// A problem with a value given as an option or environment variable.
fn override_problem(setting: &str, given_by: &str, error: &InvalidValue) -> Vec<Problem> {
    vec![
        Problem::new(
            code_of(error),
            Path::new(COMMAND_LINE),
            format!("`{setting}` {error}"),
        )
        .setting(setting)
        .help(Some(format!("it was given by {given_by}"))),
    ]
}

/// The problem code for a rejected value.
pub(crate) const fn code_of(error: &InvalidValue) -> ProblemCode {
    match error {
        InvalidValue::Credentials => ProblemCode::CredentialInAddress,
        InvalidValue::Insecure | InvalidValue::InsecureRedirect => ProblemCode::InsecureAddress,
        InvalidValue::DuplicateBranch { .. } => ProblemCode::DuplicateBranch,
        InvalidValue::ReservedTaxonomy { .. } | InvalidValue::ReservedType { .. } => {
            ProblemCode::ReservedName
        }
        InvalidValue::Unsupported { .. } => ProblemCode::UnsupportedSchema,
        InvalidValue::BadStructure { .. } => ProblemCode::BadStructure,
        InvalidValue::BadRedirect { .. } => ProblemCode::BadRedirect,
        InvalidValue::UnknownMenu { .. } => ProblemCode::UnknownMenu,
        _ => ProblemCode::InvalidValue,
    }
}

/// Help for a rejected value, when there is a specific fix.
pub(super) fn help_for(error: &InvalidValue, time_zone: Option<&str>) -> Option<String> {
    match error {
        InvalidValue::UnknownTimeZone => {
            let zones = time_zone_names();
            time_zone
                .and_then(|name| suggestion(name, zones.iter().map(String::as_str)))
                .map(|zone| format!("did you mean `{zone}`?"))
        }
        InvalidValue::Credentials => Some(
            "remove the user name and password; credentials are never kept in configuration files"
                .to_owned(),
        ),
        _ => None,
    }
}

/// Checks each entry of the `environments` table, then the set as a whole.
fn environments(leaf: &Leaf<'_>, entries: &[(Key, Node)]) -> Result<Environments, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut map = BTreeMap::new();
    for (key, node) in entries {
        let setting = format!("environments.{}", key.name);
        let entry = Leaf {
            file: leaf.file,
            field: leaf.field,
            setting,
            node,
            layer: leaf.layer,
        };
        let name = EnvironmentName::new(key.name.clone()).map_err(|e| {
            vec![
                Problem::new(
                    ProblemCode::InvalidValue,
                    leaf.file,
                    format!("the environment name `{}` {e}", key.name),
                )
                .at(key.position)
                .setting(&entry.setting),
            ]
        });
        let branch = match &node.value {
            Value::String(text) => entry.check(BranchName::new(text.clone())),
            other => Err(vec![
                Problem::new(
                    ProblemCode::WrongType,
                    leaf.file,
                    format!(
                        "`{}` must be a string, but is {}",
                        entry.setting,
                        other.kind()
                    ),
                )
                .at(node.position)
                .setting(&entry.setting)
                .expected(FieldKind::String.article()),
            ]),
        };
        match (name, branch) {
            (Ok(name), Ok(branch)) => {
                map.insert(name, (branch, node.position));
            }
            (name, branch) => {
                problems.extend(name.err().into_iter().flatten());
                problems.extend(branch.err().into_iter().flatten());
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let positions: BTreeMap<EnvironmentName, Position> = map
        .iter()
        .map(|(name, (_, position))| (name.clone(), *position))
        .collect();
    let branches = map
        .into_iter()
        .map(|(name, (branch, _))| (name, branch))
        .collect();
    Environments::new(branches).map_err(|error| {
        let at = match &error {
            InvalidValue::DuplicateBranch { environment, .. } => {
                positions.get(environment).copied()
            }
            _ => None,
        };
        let setting = match &error {
            InvalidValue::DuplicateBranch { environment, .. } => {
                format!("environments.{environment}")
            }
            _ => leaf.setting.clone(),
        };
        let problem = Problem::new(code_of(&error), leaf.file, format!("`{setting}` {error}"))
            .setting(setting)
            .at(at.unwrap_or(leaf.node.position));
        vec![problem]
    })
}
