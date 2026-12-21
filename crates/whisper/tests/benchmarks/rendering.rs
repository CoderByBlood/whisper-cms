//! Rendering a post from an open index, as a server answers requests: an ordinary one, one with a
//! link in every section, and one with much HTML.

use std::path::Path;
use std::time::Duration;

use adapter_markup::Markdown;
use application::content::SiteRules;
use application::index::{ContentIndex, IndexStore};
use application::visibility::Visitors;
use domain::content::{ContentId, ContentKind, ContentPath};

use crate::sites::{MOMENT, Site, Which};
use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "rendering/ordinary-post",
        rounds: 10,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: |folder, rounds| render(folder, rounds, "ordinary", 20, "<a href=\"/2026/", 2),
    },
    Benchmark {
        name: "rendering/many-links",
        rounds: 5,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: |folder, rounds| render(folder, rounds, "links", 60, "<a href=\"/2026/", 60),
    },
    Benchmark {
        name: "rendering/much-html",
        rounds: 5,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: |folder, rounds| render(folder, rounds, "html", 0, "<kbd>", 40),
    },
];

/// Renders the post `name` of the plain site, which must have these numbers of headings and of
/// `part` in its HTML.
fn render(
    folder: &Path,
    rounds: u32,
    name: &str,
    headings: usize,
    part: &str,
    parts: usize,
) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let configuration = site.configuration()?;
    let index = site.index().open().map_err(text)?;
    let visitors = Visitors::new(&index, MOMENT.parse().map_err(text)?);
    let path = ContentPath::new(&format!("special/{name}")).map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    timed(rounds, |_| {
        let item = index.get(&id).map_err(text)?.ok_or("the post is missing")?;
        let rendered = visitors
            .render(&Markdown, SiteRules::of(&configuration), &item)
            .map_err(text)?
            .map_err(text)?;
        let found = (rendered.outline.len(), rendered.html.matches(part).count());
        expect(found == (headings, parts), found)
    })
}
