//! Rendering a template, with what it records (specs/023-template-engine FR-022).

use std::time::Instant;

use domain::configuration::TimeZoneName;
use domain::policy::ExtensionId;
use domain::template::{RenderFailure, TemplateName, Value};

use super::TemplateEngine;
use crate::telemetry::catalogue::{TEMPLATE_RENDER_DURATION, TEMPLATE_RENDERINGS};
use crate::telemetry::{Label, Metrics};

/// Renders `name` of the compiled `templates` of `theme` with `context`, showing dates in
/// `time_zone`.
///
/// Runs in the span `whisper.template.render` with the theme, the template, the outcome, and the
/// reason; counts the rendering in `whisper.template.renderings` and times it in
/// `whisper.template.render.duration`. A failure is the warning `a template failed to render`
/// with the theme, the template where it failed, its line and column, and the reason. No value of
/// the context is ever recorded.
///
/// # Errors
///
/// The engine's [`RenderFailure`]; what was rendered before it is dropped.
pub fn render<E: TemplateEngine, M: Metrics>(
    engine: &E,
    metrics: &M,
    theme: &ExtensionId,
    templates: &E::Templates,
    name: &TemplateName,
    context: &Value,
    time_zone: &TimeZoneName,
) -> Result<String, RenderFailure> {
    let span = tracing::info_span!(
        "whisper.template.render",
        theme = %theme,
        template = %name,
        outcome = tracing::field::Empty,
        reason = tracing::field::Empty,
    );
    span.in_scope(|| {
        let started = Instant::now();
        let mut out = String::new();
        let result = engine
            .render(templates, name, context, time_zone, &mut out)
            .map(|()| out);
        record(metrics, &span, theme, result.as_ref().err(), started);
        result
    })
}

/// Records a rendering that began at `started` and ended in `failure`, if it failed.
fn record(
    metrics: &impl Metrics,
    span: &tracing::Span,
    theme: &ExtensionId,
    failure: Option<&RenderFailure>,
    started: Instant,
) {
    let (outcome, reason) = failure.map_or(("rendered", "none"), |failure| {
        tracing::warn!(
            theme = %theme,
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
