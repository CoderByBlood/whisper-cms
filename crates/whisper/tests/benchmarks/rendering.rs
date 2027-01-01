//! Rendering a post from an open index, as a server answers requests: an ordinary one, one with a
//! link in every section, one with much HTML, one with components, and one with pictures of a library; and reading the HTML that the index has of one.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use adapter_cache::MemoryItems;
use adapter_markup::Markdown;
use adapter_sandbox::FairPlaces;
use application::content::SiteRules;
use application::index::{ContentIndex, IndexStore};
use application::markup::{ContentMarkup, Excess, MarkupReport, MarkupRules, Rendered, Source};
use application::places::{CostlyPlaces, Places as _};
use application::serving::{AboutSite, Reader, SiteView};
use application::visibility::Visitors;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::extension::ShownText;
use domain::html::RenderedContent;
use domain::media::{
    Library, LibraryName, LibrarySource, LibrarySources, MediaHosts, MediaPlugin, MediaProvider,
    ProviderValues, Widths, WrittenVariants,
};
use domain::policy::ExtensionId;
use testkit::components::of_plugins;

use crate::sites::{MOMENT, Site, Which};
use crate::{Benchmark, Discarded, expect, text, timed};

/// A place that nobody waits for.
const ONE: CostlyPlaces = CostlyPlaces {
    running: 1,
    waiting: 0,
    patience: Duration::ZERO,
};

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
        name: "rendering/components",
        rounds: 5,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: components,
    },
    Benchmark {
        name: "rendering/pictures",
        rounds: 5,
        tolerance: None,
        at_most: None,
        site: Some(Which::Plain),
        work: pictures,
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
    Benchmark {
        name: "rendering/short-excerpt",
        rounds: 5_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| excerpt(rounds, 100),
    },
    Benchmark {
        name: "rendering/long-excerpt",
        rounds: 5_000,
        tolerance: None,
        // Reading all would take hundreds of times as much (specs/030-site-search SC-005).
        at_most: Some((10.0, "rendering/short-excerpt")),
        site: None,
        work: |_, rounds| excerpt(rounds, 100_000),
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

/// Reads the first words of a paragraph of `words` words, as a list does for each of its items.
fn excerpt(rounds: u32, words: usize) -> Result<Duration, String> {
    let content = RenderedContent {
        html: format!("<p>{}</p>", "word ".repeat(words)),
        outline: Vec::new(),
        uses: Vec::new(),
    };
    timed(rounds, |_| {
        let excerpt = content.first_words(55);
        expect(excerpt.matches("word").count() == 55, excerpt)
    })
}

/// Renders a post in which each component of a plugin is used ten times: a body that a rebuild reads once, and a
/// server only until all that it leads to has appeared (specs/036-content-components SC-006).
fn components(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let configuration = site.configuration()?;
    let index = site.index().open().map_err(text)?;
    let visitors = Visitors::new(&index, MOMENT.parse().map_err(text)?);
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    let mut item = index.get(&id).map_err(text)?.ok_or("the post is missing")?;
    item.body = USES.repeat(10);
    let shop = of_plugins(&["acme/shop"]);
    let rules = SiteRules::of(&configuration).with_components(&shop);
    timed(rounds, |_| {
        let rendered = visitors
            .render(&Markdown, rules, &item)
            .map_err(text)?
            .map_err(text)?;
        let found = (rendered.uses.len(), rendered.html.matches("<kbd>").count());
        expect(found == (60, 10), found)
    })
}

/// Each component of [`of_plugins`] once, one of them within another.
const USES: &str = "Text **before** them.\n\n<acme-shop-facts time=\"25\" difficulty=\"easy\" />\n\n\
    <acme-shop-notice kind=\"warning\">\n\nPress <acme-shop-key>K</acme-shop-key> before \
    <acme-shop-day on=\"2026-12-26T18:00:00Z\" />, or <acme-shop-button to=\"/x/\" label=\"go\" />.\n\n\
    </acme-shop-notice>\n\n<acme-shop-picture file=\"https://example.com/a.png\" alt=\"A boat\" />\n\n";

/// Renders a post with twenty pictures that a service has, each in three widths (specs/037-media-references SC-008).
fn pictures(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let configuration = site.configuration()?;
    let index = site.index().open().map_err(text)?;
    let visitors = Visitors::new(&index, MOMENT.parse().map_err(text)?);
    let path = ContentPath::new("special/ordinary").map_err(text)?;
    let id = ContentId::new(ContentKind::Post, path);
    let mut item = index.get(&id).map_err(text)?.ok_or("the post is missing")?;
    item.body = "Text **before** it.\n\n![A boat](library:photos/2026/boat.jpg)\n\n".repeat(20);
    let library = library()?;
    let rules = SiteRules::of(&configuration).with_library(&library);
    timed(rounds, |_| {
        let rendered = visitors
            .render(&Markdown, rules, &item)
            .map_err(text)?
            .map_err(text)?;
        let found = rendered.html.matches("/w1280/2026/boat.jpg").count();
        expect(found == 20, found)
    })
}

/// A library whose source `photos` has pictures in three widths.
fn library() -> Result<Library, String> {
    let about = ShownText::new("Photos", ShownText::DESCRIPTION).map_err(text)?;
    let variants = WrittenVariants {
        widths: Widths::new(&[320, 640, 1280]).map_err(text)?,
        address: "https://a.example/w{width}/{name}",
        local: None,
    };
    let provider = MediaProvider::new(
        about,
        ProviderValues::default(),
        "https://a.example/{name}",
        Some(variants),
    );
    let provider = provider.map_err(|wrong| format!("{wrong:?}"))?;
    let plugin = ExtensionId::parse("acme/photocloud").map_err(text)?;
    let hosts = MediaHosts::new(&["a.example"]).map_err(|(_, error)| text(error))?;
    let source = LibrarySource {
        plugin: plugin.clone(),
        values: BTreeMap::new(),
    };
    let name = LibraryName::new("photos").map_err(text)?;
    let sources = LibrarySources::new([(name, source)].into(), None).map_err(text)?;
    let plugins = [(plugin, MediaPlugin::Sound(Some(Box::new(provider)), hosts))];
    Ok(Library::new(&sources, &plugins.into()))
}

/// Reads the HTML of the ordinary post of the plain site, as for a visitor who is the first to ask.
fn stored(folder: &Path, rounds: u32) -> Result<Duration, String> {
    let site = Site::plain(folder);
    let configuration = site.configuration()?;
    let places = FairPlaces::new(ONE);
    let view = SiteView {
        index: &site.index().open().map_err(text)?,
        site: &configuration,
        components: domain::component::Components::NONE,
        library: domain::media::Library::NONE,
        about: &AboutSite::default(),
        rendered: &MemoryItems::new(0),
        markup: &Unused,
        metrics: &Discarded,
        turn: places.turn(),
        moment: MOMENT.parse().map_err(text)?,
        reader: Reader::Visitor,
        kept_out: false,
        icon: None,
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
    fn inspect(&self, _: &str, _: MarkupRules<'_>) -> MarkupReport {
        MarkupReport::default()
    }

    fn render(&self, _: &str, _: MarkupRules<'_>, _: impl Source) -> Result<Rendered, Excess> {
        Ok(Rendered::default())
    }
}
