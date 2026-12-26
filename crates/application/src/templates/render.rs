//! Rendering a template, with what it records (specs/023-template-engine FR-022).

use std::fmt::Display;
use std::time::Instant;

use domain::template::{RenderFailure, TemplateName, Value};

use super::{RenderSettings, TemplateEngine};
use crate::telemetry::catalogue::{TEMPLATE_RENDER_DURATION, TEMPLATE_RENDERINGS};
use crate::telemetry::{Label, Metrics};

/// Renders `name` of the compiled `templates` with `context`, as `settings` say. `whose` gives the theme that a
/// template is from, and is told whether the original of a parent is meant.
///
/// Runs in the span `whisper.template.render` with the theme, the template, the outcome, and the
/// reason; counts the rendering in `whisper.template.renderings` and times it in
/// `whisper.template.render.duration`. A failure is the warning `a template failed to render`
/// with the template where it failed, the theme that it is from, its line and column, and the reason. No value
/// of the context is ever recorded.
///
/// # Errors
///
/// The engine's [`RenderFailure`]; what was rendered before it is dropped.
pub fn render<E: TemplateEngine, M: Metrics, T: Display>(
    engine: &E,
    metrics: &M,
    whose: &impl Fn(&TemplateName, bool) -> T,
    templates: &E::Templates,
    name: &TemplateName,
    context: &Value,
    settings: &RenderSettings<'_>,
) -> Result<String, RenderFailure> {
    let span = tracing::info_span!(
        "whisper.template.render",
        theme = %whose(name, false),
        template = %name,
        outcome = tracing::field::Empty,
        reason = tracing::field::Empty,
    );
    span.in_scope(|| {
        let started = Instant::now();
        let mut out = String::new();
        let result = engine
            .render(templates, name, context, settings, &mut out)
            .map(|()| out);
        record(metrics, &span, whose, result.as_ref().err(), started);
        result
    })
}

/// Records a rendering that began at `started` and ended in `failure`, if it failed.
fn record<T: Display>(
    metrics: &impl Metrics,
    span: &tracing::Span,
    whose: &impl Fn(&TemplateName, bool) -> T,
    failure: Option<&RenderFailure>,
    started: Instant,
) {
    let (outcome, reason) = failure.map_or(("rendered", "none"), |failure| {
        tracing::warn!(
            theme = %whose(&failure.template, failure.original),
            template = %failure.template,
            line = failure.line,
            column = failure.column,
            reason = failure.reason.as_str(),
            "a template failed to render"
        );
        ("failed", failure.reason.as_str())
    });
    span.record("outcome", outcome);
    span.record("reason", reason);
    let labels = [Label::new("outcome", outcome), Label::new("reason", reason)];
    metrics.add(&TEMPLATE_RENDERINGS, 1, &labels);
    let time = started.elapsed().as_secs_f64();
    metrics.record(
        &TEMPLATE_RENDER_DURATION,
        time,
        &[Label::new("outcome", outcome)],
    );
}
