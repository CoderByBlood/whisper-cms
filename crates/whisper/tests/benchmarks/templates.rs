//! Rendering a theme's template: the post page of an ordinary blog, and the same page written by
//! hand in Rust with the same escapers, which it may cost at most four times
//! (specs/023-template-engine SC-008, research R14).

use std::path::PathBuf;
use std::time::Duration;

use adapter_templates::{Compiled, Templates};
use application::templates::{RenderSettings, TemplateEngine, TemplateSource};
use domain::configuration::TimeZoneName;
use domain::template::{TemplateLanguage, TemplateName};
use testkit::blog::{BLOG, by_hand, post};

use crate::{Benchmark, expect, text, timed};

pub const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "templates/render",
        rounds: 4_000,
        tolerance: None,
        at_most: Some((4.0, "templates/by-hand")),
        site: None,
        work: |_, rounds| render(rounds),
    },
    Benchmark {
        name: "templates/by-hand",
        rounds: 12_000,
        tolerance: None,
        at_most: None,
        site: None,
        work: |_, rounds| written(rounds),
    },
];

/// The compiled templates of the blog.
fn compiled() -> Result<Compiled, String> {
    let names = BLOG
        .iter()
        .map(|(name, source)| {
            let name = TemplateName::new(name).map_err(text)?;
            let file = PathBuf::from(name.file());
            Ok((name, file, *source))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sources: Vec<TemplateSource<'_>> = names
        .iter()
        .map(|(name, file, text)| TemplateSource {
            name,
            file,
            text: text.as_bytes(),
            original: false,
        })
        .collect();
    Templates
        .compile(TemplateLanguage::Jinja, &sources, &[])
        .map_err(text)
}

/// Renders the post page, which must be the page written by hand.
fn render(rounds: u32) -> Result<Duration, String> {
    let templates = compiled()?;
    let context = post();
    let name = TemplateName::new("post").map_err(text)?;
    let expected = by_hand();
    let zone = TimeZoneName::utc();
    timed(rounds, |_| {
        let mut page = String::new();
        let rendered = Templates.render(
            &templates,
            &name,
            &context,
            &RenderSettings::new(&zone),
            &mut page,
        );
        expect(rendered.is_ok() && page == expected, &rendered)
    })
}

/// Writes the post page by hand.
fn written(rounds: u32) -> Result<Duration, String> {
    timed(rounds, |_| {
        let page = by_hand();
        expect(page.len() > 5_000, page.len())
    })
}
