//! URL resolution on an open index, as a server answers requests: an item, an archive, an address
//! that redirects because its item moved, and an address that names nothing.

use std::path::Path;
use std::time::Duration;

use application::index::IndexStore;
use application::visibility::Visitors;
use domain::address::{RequestPath, Resolution, Target};
use domain::redirect::RedirectReason;

use crate::sites::{ITEMS, MOMENT, MOVED, Site, Which};
use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "resolution/item",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: |folder, rounds| {
            // Posts that have not moved.
            let requests: Vec<_> = (MOVED..ITEMS).step_by(2).map(post).collect();
            resolve(folder, rounds, &requests, |resolution| {
                matches!(resolution, Resolution::Found { target, .. }
                    if matches!(target.target, Target::Item(_)))
            })
        },
    },
    Benchmark {
        name: "resolution/archive",
        rounds: 1_500,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: |folder, rounds| {
            let requests = (0..15).map(|at| format!("/category/c{}/d{}/", at % 5, at % 3));
            resolve(
                folder,
                rounds,
                &requests.collect::<Vec<_>>(),
                |resolution| {
                    matches!(resolution, Resolution::Found { target, .. }
                    if matches!(target.target, Target::Term(_)))
                },
            )
        },
    },
    Benchmark {
        name: "resolution/redirect",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: |folder, rounds| {
            let requests: Vec<_> = (0..MOVED).step_by(2).map(post).collect();
            resolve(folder, rounds, &requests, |resolution| {
                matches!(
                    resolution,
                    Resolution::Redirect {
                        reason: RedirectReason::Automatic,
                        ..
                    }
                )
            })
        },
    },
    Benchmark {
        name: "resolution/not-found",
        rounds: 1_000,
        tolerance: None,
        at_most: None,
        site: Some(Which::Full),
        work: |folder, rounds| {
            let requests = (0..100).map(|at| format!("/2026/01/01/nothing-{at}/"));
            resolve(
                folder,
                rounds,
                &requests.collect::<Vec<_>>(),
                |resolution| *resolution == Resolution::NotFound,
            )
        },
    },
];

/// The address post `index` of the full site had at first.
fn post(index: usize) -> String {
    format!(
        "/2026/{:02}/{:02}/p{index}/",
        1 + index % 12,
        1 + index % 28
    )
}

/// Resolves `requests` in turn, one each round, each of which must be `right`.
fn resolve(
    folder: &Path,
    rounds: u32,
    requests: &[String],
    right: impl Fn(&Resolution) -> bool,
) -> Result<Duration, String> {
    let site = Site::full(folder);
    let configuration = site.configuration()?;
    let index = site.index().open().map_err(text)?;
    let visitors = Visitors::new(&index, MOMENT.parse().map_err(text)?);
    timed(rounds, |round| {
        let request = usize::try_from(round)
            .ok()
            .and_then(|round| requests.get(round % requests.len()))
            .ok_or("there are no requests")?;
        let path = RequestPath::parse(request, configuration.base_address()).map_err(text)?;
        let resolution = visitors.resolve(&path).map_err(text)?;
        expect(right(&resolution), (request, &resolution))
    })
}
