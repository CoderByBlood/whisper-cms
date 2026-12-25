//! Rendering a post from an open index, as a server answers requests: an ordinary one, one with a
//! link in every section, and one with much HTML; and reading the HTML that the index has of one.

use std::path::Path;
use std::time::Duration;

use adapter_cache::MemoryItems;
use adapter_markup::Markdown;
use application::content::SiteRules;
use application::index::{ContentIndex, IndexStore};
use application::markup::{ContentMarkup, Excess, LinkAnswer, MarkupReport};
use application::places::CostlyPlaces;
use application::serving::{AboutSite, Reader, SiteView};
use application::visibility::Visitors;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::html::{AddressUse, PermittedHtml, RenderedContent};

use crate::sites::{MOMENT, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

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
    Benchmark {
        name: "rendering/stored-post",
        rounds: 1_000,
        tolerance: None,
        // What storing it is for.
        at_most: Some((0.1, "rendering/ordinary-post")),
        site: Some(Which::Plain),
        work: stored,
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

/// Reads the HTML of the ordinary post of the plain site, as for a visitor who is the first to ask.
fn stored(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let configuration = site.configuration()?;
    let places = CostlyPlaces::with(1, 0, Duration::ZERO);
    let view = SiteView {
        index: &site.index().open().map_err(text)?,
        site: &configuration,
        about: &AboutSite::default(),
        rendered: &MemoryItems::new(0),
        markup: &Unused,
        metrics: &Discarded,
        turn: places.turn(),
        moment: MOMENT.parse().map_err(text)?,
        reader: Reader::Visitor,
    };
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    timed(rounds, |_| {
        let content = view.rendered(&id).map_err(text)?;
        let headings = content.map(|content| content.outline.len());
        expect(headings == Some(20), headings)
    })
}

/// Markdown that nothing may render here.
struct Unused;

impl ContentMarkup for Unused {
    fn inspect(&self, _: &str, _: &PermittedHtml) -> MarkupReport {
        MarkupReport::default()
    }

    fn render(
        &self,
        _: &str,
        _: &PermittedHtml,
        _: impl FnMut(&str, AddressUse) -> LinkAnswer,
    ) -> Result<RenderedContent, Excess> {
        Ok(RenderedContent::default())
    }
}
