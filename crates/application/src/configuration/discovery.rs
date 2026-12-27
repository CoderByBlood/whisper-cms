//! What crawlers are told: the `[discovery]` and `[sitemap]` tables
//! (specs/038-sitemaps-discovery contracts/configuration.md).

use std::collections::BTreeSet;

use domain::configuration::{
    Discovery, EnvironmentName, Environments, InvalidValue, NoPublic, SitemapSettings,
};
use domain::content::{ContentTypes, Taxonomies, TaxonomySlug};

use super::search::left_out;
use super::walk::{Leaf, Walk, shown, take};
use super::{Problem, ProblemCode, Value};

/// The setting that names the public environment.
const PUBLIC: &str = "discovery.public_environment";

/// Whether search engines may list the site that `walk` describes, and which of its `environments`,
/// which are `None` when they have problems of their own; the problems go into `problems`.
pub(super) fn site_discovery(
    walk: &Walk<'_>,
    environments: Option<&Environments>,
    problems: &mut Vec<Problem>,
) -> Discovery {
    let search_engines = switch(walk, "discovery.search_engines", problems);
    let public = walk.leaf(PUBLIC).map(|leaf| {
        leaf.string()
            .and_then(|name| leaf.check(EnvironmentName::new(name)))
    });
    let wrong = matches!(public, Some(Err(_)));
    let public = take(public, problems);
    if let Some(environments) = environments.filter(|_| !wrong)
        && let Err(error) = environments.public(public.as_ref())
    {
        problems.extend(no_public(walk, environments, error));
    }
    Discovery {
        search_engines,
        public,
    }
}

/// The problem with the public environment of a site with `environments`.
fn no_public(walk: &Walk<'_>, environments: &Environments, error: NoPublic) -> Option<Problem> {
    let names: Vec<String> = environments
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect();
    let names = names.join(", ");
    let (setting, code, message, help) = match error {
        NoPublic::Unclear => (
            "environments",
            ProblemCode::NoPublicEnvironment,
            format!(
                "the site has the environments {names}, and it is not clear which one search engines \
                 may list"
            ),
            "name it: write `public_environment = \"…\"` below a line `[discovery]`".to_owned(),
        ),
        NoPublic::Unknown => (
            PUBLIC,
            ProblemCode::UnknownEnvironment,
            format!("`{PUBLIC}` names an environment that the site does not have"),
            format!("use one of {names}"),
        ),
    };
    walk.leaf(setting).map(|leaf| {
        let problem = Problem::new(code, leaf.file, message);
        let problem = problem.at(leaf.node.position).setting(setting);
        problem.help(Some(help))
    })
}

/// What the sitemap has that `walk` describes, for a site with `types` and `taxonomies`, each `None`
/// when it has problems of its own; the problems go into `problems`.
pub(super) fn sitemap_settings(
    walk: &Walk<'_>,
    (types, taxonomies): (Option<&ContentTypes>, Option<&Taxonomies>),
    problems: &mut Vec<Problem>,
) -> SitemapSettings {
    let without = walk
        .leaf("sitemap.without_taxonomies")
        .map(|leaf| without_taxonomies(leaf, taxonomies));
    SitemapSettings {
        enabled: switch(walk, "sitemap.enabled", problems),
        without_types: left_out(walk, "sitemap.without_types", types, problems),
        without_taxonomies: take(without, problems).unwrap_or_default(),
        authors: switch(walk, "sitemap.authors", problems),
    }
}

/// The value of `setting`, which is on when `walk` has none.
fn switch(walk: &Walk<'_>, setting: &str, problems: &mut Vec<Problem>) -> bool {
    take(walk.leaf(setting).map(Leaf::boolean), problems).unwrap_or(true)
}

/// The taxonomies that `leaf` lists, each one of `taxonomies`.
fn without_taxonomies(
    leaf: &Leaf<'_>,
    taxonomies: Option<&Taxonomies>,
) -> Result<BTreeSet<TaxonomySlug>, Vec<Problem>> {
    let Value::Array(entries) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let known = |taxonomies: &Taxonomies| {
        let names: Vec<String> = taxonomies
            .iter()
            .map(|taxonomy| format!("`{}`", taxonomy.slug()))
            .collect();
        names.join(", ")
    };
    let mut problems = Vec::new();
    let mut found = BTreeSet::new();
    for entry in entries {
        let Value::String(name) = &entry.value else {
            problems.push(leaf.wrong_type(&entry.value).at(entry.position));
            continue;
        };
        let Some(taxonomies) = taxonomies else {
            continue;
        };
        let same = taxonomies
            .iter()
            .find(|taxonomy| taxonomy.slug().as_str() == name);
        if let Some(taxonomy) = same {
            found.insert(taxonomy.slug().clone());
        } else {
            let help = format!(
                "use {}, or declare the taxonomy in `[taxonomies.{}]`",
                known(taxonomies),
                shown(name)
            );
            let problem = leaf.problem(&InvalidValue::UnknownTaxonomy);
            problems.push(problem.at(entry.position).help(Some(help)));
        }
    }
    if problems.is_empty() {
        Ok(found)
    } else {
        Err(problems)
    }
}
