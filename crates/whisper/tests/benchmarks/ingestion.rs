//! Ingestion: checking a site's content, as `whisper validate` does, and rebuilding its index.

use std::path::Path;
use std::time::Duration;

use adapter_config::{ContentDirectory, DocumentFrontMatter};
use adapter_markup::Markdown;
use application::content::{Formats, SiteRules, check_content};

use crate::sites::{DECLARED, ITEMS, MOVED, SPECIAL, Site, Which};
use crate::{Benchmark, Discarded, expect, policy, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "ingestion/check-content",
        rounds: 1,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: check,
    },
    Benchmark {
        name: "ingestion/rebuild-index",
        rounds: 1,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: |folder, rounds| {
            let posts = ITEMS + SPECIAL.len();
            rebuild(&Site::plain(folder), rounds, [posts, 0, 0, 0])
        },
    },
    Benchmark {
        name: "ingestion/rebuild-index-full",
        rounds: 1,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: |folder, rounds| {
            // Each moved item has one address it had before.
            let counts = [ITEMS / 2, ITEMS / 2, DECLARED, MOVED];
            rebuild(&Site::full(folder), rounds, counts)
        },
    },
];

fn check(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let (configuration, policy) = (site.configuration()?, policy::policy()?);
    let repository = site.repository();
    timed(rounds, |_| {
        let formats = Formats {
            front_matter: &DocumentFrontMatter,
            markup: &Markdown,
        };
        let rules = SiteRules::of(&configuration);
        let files = &ContentDirectory;
        let checked = check_content(
            files,
            formats,
            &Discarded,
            &repository,
            rules,
            Some(&policy),
        );
        let items = checked.set.items().count();
        expect(
            checked.invalid.is_none() && items == ITEMS + SPECIAL.len(),
            (items, checked.invalid),
        )
    })
}

/// Rebuilds the index of `site`, which must hold these numbers of posts, recipes, and declared and
/// automatic redirects.
pub fn rebuild(site: &Site, rounds: u32, counts: [usize; 4]) -> Result<Duration, String> {
    let (configuration, policy) = (site.configuration()?, policy::policy()?);
    let index = site.fresh_index()?;
    timed(rounds, |_| {
        let rebuilt = site.rebuild(&configuration, &policy, &index)?;
        let recipes = rebuilt.build.custom.values().sum();
        let found = [
            rebuilt.build.posts,
            recipes,
            rebuilt.declared,
            rebuilt.automatic,
        ];
        expect(found.map(usize::try_from) == counts.map(Ok), found)
    })
}
