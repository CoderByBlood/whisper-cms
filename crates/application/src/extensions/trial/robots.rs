//! What robots.txt says because of an extension (specs/038-sitemaps-discovery contracts/sdk.md, *Test files*).

use domain::configuration::CrawlerRules;
use domain::discovery::robots;
use domain::extension::trial::{Outcome, StepResult};
use domain::extension::{Access, Capability, Manifest};

/// The lines that robots.txt of a site whose owner has these `rules` has because of the extension with `manifest`,
/// if `access` lets it tell crawlers something.
pub(super) fn said(manifest: &Manifest, access: &Access, rules: &CrawlerRules) -> StepResult {
    let granted = access.granted().contains(&Capability::GuideCrawlers);
    let declared = granted.then_some((manifest.id(), &manifest.crawlers));
    let mut lines = Vec::new();
    let mut of = None;
    for (crawler, path) in robots(rules, declared.as_slice(), None).added {
        if crawler != of {
            lines.extend({ crawler.iter() }.map(|name| format!("User-agent: {name}")));
            of = crawler;
        }
        lines.push(format!("Disallow: {path}"));
    }
    StepResult {
        robots: Some(lines),
        ..StepResult::not_run(Outcome::Completed)
    }
}
