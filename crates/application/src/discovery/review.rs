//! What the owner may want to know of the files for crawlers (specs/038-sitemaps-discovery FR-028).

use std::collections::BTreeMap;
use std::path::Path;

use domain::configuration::{CrawlerName, SiteConfiguration};
use domain::discovery::{RuleLeftOut, SitemapFile, WhyLeftOut, robots};
use domain::extension::{Access, Capability, ExtensionKind, Manifest, PackagePath};
use domain::policy::{ExtensionId, PolicySet};

use crate::extensions::{CheckedPackage, InstalledExtensions, Notice, NoticeCode, at};

/// A notice for a `site` below a path, whose settings are in `file`: crawlers look for `robots.txt` at the top of
/// a host only, where something else is. `None` when it would say nothing of the site.
#[must_use]
pub fn review_robots(file: &Path, site: &SiteConfiguration) -> Option<Notice> {
    let base = site.base_address();
    let listed = site.discovery().search_engines && site.sitemap().enabled;
    let rules = !site.crawlers().is_empty();
    if site.discovery_files().top_of_host || !(listed || rules) {
        return None;
    }
    let line = SitemapFile::Whole.written(base);
    let help = match (listed, rules) {
        (true, false) => {
            format!("add this line to the robots.txt of the host: `Sitemap: {line}`")
        }
        (true, true) => format!(
            "add this line to the robots.txt of the host, `Sitemap: {line}`, and the rules of `[robots]`, which \
             nobody reads here"
        ),
        (false, _) => {
            "add the rules of `[robots]` to the robots.txt of the host, as nobody reads them here"
                .to_owned()
        }
    };
    let origin = base.origin();
    Some(Notice {
        code: NoticeCode::RobotsElsewhere,
        file: file.to_owned(),
        message: format!(
            "crawlers look for robots.txt only at `{origin}/robots.txt`, and this site is below `{}`",
            base.path()
        ),
        help,
    })
}

/// A notice for what the `installed` extensions, whose folder is `top`, say that crawlers may not read and that is
/// not in the robots.txt of `site`: one for each extension and reason. A theme that does not show the site, and an
/// extension that may not run, are told of elsewhere.
#[must_use]
pub fn review_declared(
    top: &Path,
    site: &SiteConfiguration,
    installed: &InstalledExtensions,
    policy: &PolicySet,
) -> Vec<Notice> {
    let code = site.theme().map(|theme| {
        let mut children = installed.children.iter();
        let child = children.find(|child| child.child.0 == *theme);
        child.map_or(theme, |child| &child.code.0)
    });
    let manifests = { installed.loaded.iter() }.map(CheckedPackage::manifest);
    let declaring = manifests.filter(|manifest| {
        let shows = manifest.kind != ExtensionKind::Theme || Some(manifest.id()) == code;
        shows && !manifest.crawlers.is_empty()
    });
    let mut used = Vec::new();
    let mut notices = Vec::new();
    for manifest in declaring {
        let Ok(access) = Access::of(manifest, policy.grants_for(manifest.id())) else {
            continue;
        };
        let capability = Capability::GuideCrawlers;
        let (why, help) = if !access.granted().contains(&capability) {
            (
                format!("the policy does not grant `{capability}`"),
                "grant it, or leave it: the extension runs without it",
            )
        } else if !site.discovery_files().top_of_host {
            (
                "the site is below a path, where crawlers do not look for the file".to_owned(),
                "add the rules to the robots.txt of the host if you want them",
            )
        } else {
            used.push(manifest);
            continue;
        };
        let what = "the rules";
        notices.push(not_used(top, manifest, what, &why, help));
    }
    let declared: Vec<_> = { used.iter() }
        .map(|manifest| (manifest.id(), &manifest.crawlers))
        .collect();
    let left_out = robots(site.crawlers(), &declared, None).left_out;
    for manifest in used {
        let id = manifest.id();
        for (reason, rules) in by_reason(id, &left_out) {
            let (why, help) = match reason {
                WhyLeftOut::Everyone => (
                    "they would shut out all crawlers".to_owned(),
                    "only the owner can do that, with `disallow = [\"/\"]` in `[robots]`",
                ),
                WhyLeftOut::Allowed(path) => (
                    format!("the site allows `{path}`"),
                    "nothing needs to be done, or change `allow` in `[robots]`",
                ),
                WhyLeftOut::TooLong => (
                    "the file would become too long".to_owned(),
                    "remove rules from `[robots]`, or an extension with many",
                ),
            };
            let what = format!("rules, {},", named(&rules));
            notices.push(not_used(top, manifest, &what, &why, help));
        }
    }
    notices
}

/// The rules of the extension `id` that are `left_out`, by the reason.
fn by_reason<'a>(
    id: &ExtensionId,
    left_out: &'a [RuleLeftOut],
) -> BTreeMap<&'a WhyLeftOut, Vec<&'a RuleLeftOut>> {
    let mut all: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for rule in left_out.iter().filter(|rule| rule.extension == *id) {
        all.entry(&rule.reason).or_default().push(rule);
    }
    all
}

/// The first three of `rules`, and how many more there are.
fn named(rules: &[&RuleLeftOut]) -> String {
    const SHOWN: usize = 3;
    let one = |rule: &&RuleLeftOut| {
        let crawler = rule.crawler.as_ref().map(CrawlerName::as_str);
        let crawler = crawler.map_or_default(|crawler| format!(" for {crawler}"));
        format!("`{}`{crawler}", rule.path)
    };
    let mut told: Vec<_> = rules.iter().take(SHOWN).map(one).collect();
    let more = rules.len().saturating_sub(SHOWN);
    told.extend((more > 0).then(|| format!("and {more} more")));
    told.join(", ")
}

/// The notice that `what` of the extension with `manifest` is not in robots.txt.
fn not_used(top: &Path, manifest: &Manifest, what: &str, why: &str, help: &str) -> Notice {
    let id = manifest.id();
    let folder = top.join(id.publisher().as_str()).join(id.name().as_str());
    Notice {
        code: NoticeCode::DiscoveryNotUsed,
        file: at(&folder, PackagePath::MANIFEST),
        message: format!("{what} of `{id}` for crawlers are not in robots.txt: {why}"),
        help: help.to_owned(),
    }
}
