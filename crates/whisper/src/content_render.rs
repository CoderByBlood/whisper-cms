//! `whisper content render`: an item as the safe HTML visitors get at a moment
//! (specs/016-content-rendering/contracts/whisper-cli.md).

use adapter_markup::Markdown;
use application::content::SiteRules;
use application::telemetry::Metrics;
use application::visibility::{ContentReport, RenderError, render_content};
use domain::content::{ContentId, ContentPath, ContentTypes};

use crate::cli::ContentRenderArgs;
use crate::content_list::{Refusal, listed};
use crate::report::ExitStatus;

/// `whisper content render`.
pub fn run(args: &ContentRenderArgs, metrics: &impl Metrics) -> ExitStatus {
    listed(
        &args.instance,
        args.at.as_deref(),
        args.format,
        metrics,
        |store, commit, (site, components), moment| {
            let rules = SiteRules::of(site).with_components(components);
            item_named(&args.item, rules.types)
                .ok_or(RenderError::NotFound)
                .and_then(|id| render_content(store, &Markdown, commit, rules, &id, moment))
                .map_err(Refusal::from)
        },
        |report, _| report.rendered.html.clone(),
        json,
    )
}

/// The item at `path`, such as `posts/2026/hello`, if it could be one of a site with `types`.
fn item_named(path: &str, types: &ContentTypes) -> Option<ContentId> {
    let (folder, path) = path.split_once('/')?;
    types
        .kind_of(folder)
        .zip(ContentPath::new(path).ok())
        .map(|(kind, path)| ContentId::new(kind, path))
}

/// The JSON report, as docs/schemas/content-render.schema.json describes it.
fn json(report: &ContentReport) -> serde_json::Value {
    let outline: Vec<serde_json::Value> = report
        .rendered
        .outline
        .iter()
        .map(|entry| {
            serde_json::json!({
                "level": entry.level,
                "text": entry.text,
                "anchor": entry.anchor.to_string(),
            })
        })
        .collect();
    serde_json::json!({
        "outcome": "rendered",
        "commit": report.commit.as_str(),
        "moment": report.moment.to_string(),
        "item": format!("{}/{}", report.id.kind().folder(), report.id.path()),
        "html": report.rendered.html,
        "outline": outline,
    })
}
