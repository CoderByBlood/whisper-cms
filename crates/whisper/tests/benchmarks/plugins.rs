//! What it costs that a plugin reads published content, beside its module
//! (specs/038-sitemaps-discovery plan, principle VIII).

use std::path::Path;
use std::time::Duration;

use application::content::Asked;
use application::extensions::Reading as _;
use application::serving::Answers as _;

use crate::serving::served;
use crate::sites::{MOMENT, Site, Which};
use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[Benchmark {
    name: "plugins/content",
    rounds: 100,
    tolerance: None,
    at_most: None,
    site: Some(Which::Full),
    work: content,
}];

/// Reads the item that a page shows with its text, and a page of items.
fn content(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let served = served(&Site::full(folder), folder)?;
    let moment = MOMENT.parse().map_err(text)?;
    let front = served.reading(None, moment);
    let mut asked = Asked::default();
    let newest = front.look_up(br#"{"items":"post","per_page":1}"#, false, &mut asked);
    let newest = newest.map_err(text)?;
    let address = newest
        .split_once(r#""address":"/"#)
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(address, _)| format!("/{address}"))
        .ok_or("the site has no post")?;
    timed(rounds, |_| {
        let finding = served.find(&address, None, moment).map_err(text)?;
        let reading = served.reading(finding.shown().cloned(), moment);
        let mut asked = Asked::default();
        let shown = reading.look_up(br#"{"shown":{},"text":true}"#, true, &mut asked);
        let shown = shown.map_err(text)?;
        let posts = reading.look_up(br#"{"items":"post"}"#, true, &mut asked);
        let posts = posts.map_err(text)?;
        let right = shown.contains(r#""text":""#) && posts.contains(&address);
        expect(right && asked.lookups() == 2, (shown, posts))
    })
}
